"""Compile the existing semantic decoder operations without changing its math."""
from typing import List, Optional

import torch
from torch import nn
from torch.nn import functional as F


class DecoderBlock(nn.Module):
    def __init__(self, block):
        super().__init__()
        self.num_heads = int(block.num_heads)
        self.hidden_dim = int(block.hidden_dim)
        self.norm_eps1 = float(block.norm_eps1)
        self.norm_eps2 = float(block.norm_eps2)
        for name in ("qkv_w", "qkv_b", "out_w", "out_b", "norm_w1", "norm_b1", "norm_w2", "norm_b2"):
            self.register_buffer(name, getattr(block, name).detach())
        for name in ("w1", "b1", "w2", "b2"):
            self.register_buffer(name, getattr(block.mlp, name).detach())

    def forward(self, x: torch.Tensor, k_cache: torch.Tensor, v_cache: torch.Tensor,
                attn_mask: Optional[torch.Tensor] = None):
        q, k, v = F.linear(x, self.qkv_w, self.qkv_b).chunk(3, dim=-1)
        k_cache = torch.cat([k_cache, k], dim=1)
        v_cache = torch.cat([v_cache, v], dim=1)
        batch_size, q_len, kv_len = q.shape[0], q.shape[1], k_cache.shape[1]
        q = q.view(batch_size, q_len, self.num_heads, -1).transpose(1, 2)
        k = k_cache.view(batch_size, kv_len, self.num_heads, -1).transpose(1, 2)
        v = v_cache.view(batch_size, kv_len, self.num_heads, -1).transpose(1, 2)
        mask = ~attn_mask if attn_mask is not None else None
        attn = F.scaled_dot_product_attention(q, k, v, mask)
        attn = attn.transpose(1, 2).reshape(batch_size, q_len, -1)
        attn = F.linear(attn, self.out_w, self.out_b)
        x = x + attn
        x = F.layer_norm(x, [self.hidden_dim], self.norm_w1, self.norm_b1, self.norm_eps1)
        mlp = F.linear(F.relu(F.linear(x, self.w1, self.b1)), self.w2, self.b2)
        x = x + mlp
        x = F.layer_norm(x, [self.hidden_dim], self.norm_w2, self.norm_b2, self.norm_eps2)
        return x, k_cache, v_cache


class Decoder(nn.Module):
    def __init__(self, transformer):
        super().__init__()
        self.blocks = nn.ModuleList([DecoderBlock(block) for block in transformer.blocks])

    def forward(self, x: torch.Tensor, k_cache: List[torch.Tensor], v_cache: List[torch.Tensor],
                attn_mask: Optional[torch.Tensor] = None):
        keys = torch.jit.annotate(List[torch.Tensor], [])
        values = torch.jit.annotate(List[torch.Tensor], [])
        for index, block in enumerate(self.blocks):
            x, k, v = block(x, k_cache[index], v_cache[index], attn_mask)
            keys.append(k)
            values.append(v)
        return x, keys, values


def compile_decoder(transformer):
    return torch.jit.script(Decoder(transformer).eval())
