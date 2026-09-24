"""Bounded CUDA graph; the original decoder handles unsupported inputs."""
import torch
from torch.nn import functional as F

from decoder import Decoder
from mode import GRAPH_CAPACITY


class GraphDecoder:
    def __init__(self, transformer, capacity):
        self.blocks = Decoder(transformer).blocks
        weight = self.blocks[0].qkv_w
        dim = self.blocks[0].hidden_dim
        self.capacity = capacity
        self.x = torch.empty(1, 1, dim, device=weight.device, dtype=weight.dtype)
        self.position = torch.zeros(1, device=weight.device, dtype=torch.long)
        self.indices = torch.arange(capacity, device=weight.device).view(1, 1, 1, -1)
        self.keys = [torch.zeros(1, capacity, dim, device=weight.device, dtype=weight.dtype) for _ in self.blocks]
        self.values = [torch.zeros_like(k) for k in self.keys]
        self.graph = None
        self.length = 0

    def reset(self, keys, values):
        self.length = keys[0].shape[1]
        if self.length >= self.capacity:
            raise ValueError("Prompt exceeds graph capacity")
        for k, v, source_k, source_v in zip(self.keys, self.values, keys, values):
            k.zero_()
            v.zero_()
            k[:, :self.length].copy_(source_k)
            v[:, :self.length].copy_(source_v)

    def forward(self):
        x = self.x
        mask = self.indices <= self.position
        for block, k_cache, v_cache in zip(self.blocks, self.keys, self.values):
            q, k, v = F.linear(x, block.qkv_w, block.qkv_b).chunk(3, dim=-1)
            k_cache.index_copy_(1, self.position, k)
            v_cache.index_copy_(1, self.position, v)
            q = q.view(1, 1, block.num_heads, -1).transpose(1, 2)
            k = k_cache.view(1, self.capacity, block.num_heads, -1).transpose(1, 2)
            v = v_cache.view(1, self.capacity, block.num_heads, -1).transpose(1, 2)
            attn = F.scaled_dot_product_attention(q, k, v, mask)
            attn = attn.transpose(1, 2).reshape(1, 1, -1)
            x = x + F.linear(attn, block.out_w, block.out_b)
            x = F.layer_norm(x, [block.hidden_dim], block.norm_w1, block.norm_b1, block.norm_eps1)
            x = x + F.linear(F.relu(F.linear(x, block.w1, block.b1)), block.w2, block.b2)
            x = F.layer_norm(x, [block.hidden_dim], block.norm_w2, block.norm_b2, block.norm_eps2)
        return x

    def __call__(self, x, keys, values):
        if self.length >= self.capacity:
            raise ValueError("Decode exceeds graph capacity")
        self.x.copy_(x)
        self.position.fill_(self.length)
        if self.graph is None:
            stream = torch.cuda.Stream(device=x.device)
            stream.wait_stream(torch.cuda.current_stream(x.device))
            with torch.cuda.stream(stream):
                for _ in range(3):
                    self.forward()
            torch.cuda.current_stream(x.device).wait_stream(stream)
            self.graph = torch.cuda.CUDAGraph()
            with torch.cuda.graph(self.graph, stream=stream):
                self.output = self.forward()
        self.graph.replay()
        self.length += 1
        return self.output.clone(), [k[:, :self.length] for k in self.keys], [v[:, :self.length] for v in self.values]


class GraphTransformer:
    """Single bounded graph; unsupported shapes retain upstream decoding."""
    def __init__(self, transformer, capacity=GRAPH_CAPACITY):
        self.original = transformer
        self.decoder = GraphDecoder(transformer, capacity)
        self.active = False
        self.failure = None

    def process_prompt(self, x, attn_mask, padding_mask=None, torch_sdpa=True):
        result = self.original.process_prompt(x, attn_mask, padding_mask, torch_sdpa)
        _, keys, values = result
        self.active = (not self.failure and not torch.is_grad_enabled() and x.is_cuda
                       and x.dtype == self.decoder.x.dtype and x.device == self.decoder.x.device
                       and x.shape[0] == 1 and keys[0].shape[1] < self.decoder.capacity and torch_sdpa)
        if self.active:
            self.decoder.reset(keys, values)
        return result

    def decode_next_token(self, x, keys, values, attn_mask=None, torch_sdpa=True):
        if (self.active and x.shape[:2] == (1, 1) and attn_mask is None
                and torch_sdpa and self.decoder.length < self.decoder.capacity):
            try:
                result = self.decoder(x, keys, values)
                if self.decoder.length == keys[0].shape[1] + 1 and not getattr(self, "verified", False):
                    expected = self.original.decode_next_token(x, list(keys), list(values))
                    if not torch.equal(result[0], expected[0]):
                        self.failure = "CUDA graph self-check differed; using original decoder"
                        self.active = False
                        self.decoder = None
                        return expected
                    self.verified = True
                return result
            except RuntimeError as error:
                self.failure = f"CUDA graph unavailable: {error}"
                self.decoder = None
                print(self.failure, flush=True)
        self.active = False
        return self.original.decode_next_token(x, keys, values, attn_mask, torch_sdpa)
