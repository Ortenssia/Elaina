"""Bounded reuse of deterministic v2Pro speaker embeddings (no model changes)."""
from collections import OrderedDict
from functools import wraps
import weakref


MAX_SPEAKER_REFERENCES = 8


def tensor_state(tensor):
    """Include mutation version and layout; object identity alone is insufficient."""
    return (id(tensor), tensor._version, tensor.device, tensor.dtype,
            tuple(tensor.shape), tuple(tensor.stride()), tensor.storage_offset())


def install_speaker_cache(speaker, max_entries=MAX_SPEAKER_REFERENCES):
    """Cache only eval/no-grad calls, invalidating on model/input mutations.

    Weak references do not keep retired reference audio alive. Every parameter
    and buffer participates in invalidation, including batch-norm statistics.
    Unsupported/versionless tensors use the original computation.
    """
    import torch

    if getattr(speaker, "_elaina_speaker_cache", False):
        return
    if max_entries < 1:
        raise ValueError("max_entries must be positive")
    original = speaker.compute_embedding3
    entries = OrderedDict()
    model_state = None

    @wraps(original)
    def compute(wav):
        nonlocal model_state
        model = speaker.embedding_model
        if model.training or torch.is_grad_enabled():
            entries.clear()
            return original(wav)
        try:
            state = (id(model), speaker.is_half,
                     tuple(tensor_state(p) for p in model.parameters()),
                     tuple(tensor_state(b) for b in model.buffers()))
            key = tensor_state(wav)
        except (AttributeError, RuntimeError):
            entries.clear()
            return original(wav)
        if model_state != state:
            entries.clear()
            model_state = state
        for old_key in list(entries):
            if entries[old_key][0]() is None:
                del entries[old_key]
        entry = entries.get(key)
        if entry is not None and entry[0]() is wav:
            entries.move_to_end(key)
            # The caller may modify its result; never expose the stored tensor.
            return entry[1].clone()
        result = original(wav)
        # Discard a previous version of this reference, rather than retaining it.
        for old_key in list(entries):
            if old_key[0] == id(wav):
                del entries[old_key]
        entries[key] = (weakref.ref(wav), result.detach().clone())
        while len(entries) > max_entries:
            entries.popitem(last=False)
        return result

    speaker.compute_embedding3 = compute
    speaker._elaina_speaker_cache = True
