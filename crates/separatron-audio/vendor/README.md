# Vendored code

- `signalsmith-stretch/`: [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch)
  (MIT), the time stretch that keeps the pitch. Only `signalsmith-stretch.h` and its license.
- `signalsmith-linear/`: [Signalsmith Linear](https://github.com/Signalsmith-Audio/linear) (MIT), the FFT and
  STFT it needs. Only `fft.h`, `linear.h`, `stft.h` and the license (the Apple Accelerate and Intel IPP
  back ends are not used).

Both come from the `signalsmith-stretch` crate 0.1.3 (git c4d0cbd), headers unchanged. `stretch.cpp`
(next to `build.rs`) is ours: a small C interface, built with `cc`, so no bindgen and no libclang
are needed (Windows needs only the MSVC build tools Rust already uses).
