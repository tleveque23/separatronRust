"""Whether the NVIDIA card can run the models, for the separation and lyrics workers.

PyTorch's CUDA builds leave old cards out: the CUDA 12.8 and newer builds have no code for
Maxwell and Pascal (a GeForce GTX 9xx or 10xx, an MX150) and the newest none for Volta, so
a model there fails with "no kernel image is available for execution on the device". A card
with little memory (2 GB) runs out of it in the large models. Both run on the processor.
"""
import sys

# Below this, the large models (BS-RoFormer, Whisper) run out of memory: a "4 GB" card
# reports about 4096 MiB, a 3 GB card 3072.
MIN_MEMORY_MIB = 3500

# Words of a failure that comes from the card, not from the song or the model.
CUDA_FAILURE = (
    "CUDA error", "CUDA out of memory", "OutOfMemoryError", "cudaError", "no kernel image",
    "CUBLAS_STATUS", "CUDNN_STATUS", "cuDNN error", "AcceleratorError", "CUDAExecutionProvider",
)


def is_cuda_failure(text):
    """True when a failure's message says the card failed: the step can run again on the processor."""
    return any(word in (text or "") for word in CUDA_FAILURE)


def cuda_problem():
    """None when CUDA can run the models (or there is no CUDA at all: the processor anyway),
    else why it can't, in a sentence for the log."""
    try:
        import torch

        if not torch.cuda.is_available():
            return None
    except Exception:  # noqa: BLE001 - no PyTorch CUDA: the processor anyway
        return None
    try:
        name = torch.cuda.get_device_name(0)
        major, minor = torch.cuda.get_device_capability(0)
        memory = torch.cuda.get_device_properties(0).total_memory // (1024 * 1024)
        built = " ".join(torch.cuda.get_arch_list())
    except Exception as error:  # noqa: BLE001
        return f"the card can't be read: {error}"
    card = f"{name} (compute capability {major}.{minor}, {memory} MiB)"
    if memory < MIN_MEMORY_MIB:
        return f"{card} has less than {MIN_MEMORY_MIB} MiB of memory"
    try:
        # One small operation: it fails at once when this PyTorch has no code for the card.
        (torch.ones(16, device="cuda") * 2).sum().item()
    except Exception as error:  # noqa: BLE001
        return f"this PyTorch (built for {built}) can't run on {card}: {error}"
    return None


def hide_cuda():
    """Makes PyTorch, and so audio-separator, see no CUDA card: the models run on the processor."""
    try:
        import torch

        torch.cuda.is_available = lambda: False
    except Exception:  # noqa: BLE001
        pass


def cuda_refused():
    """True when there is an NVIDIA card PyTorch can't use: the models run on the processor, and
    stderr says why. False without one (a Mac runs the models on its own GPU, Metal) or when it works."""
    problem = cuda_problem()
    if problem:
        print(f"NVIDIA card not used, the processor runs the models: {problem}", file=sys.stderr)
        return True
    return False


def use_cuda():
    """True when the models should run on CUDA. Says on stderr why not, when there is a card."""
    if cuda_refused():
        return False
    try:
        import torch

        return torch.cuda.is_available()
    except Exception:  # noqa: BLE001
        return False
