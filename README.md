# figline

`figline` renders 2D scientific charts (`line`, `scatter`, `bar`, `hist`, `heatmap`) to PNG, SVG, and vector PDF in Rust using `tiny-skia`, `parley`, `skrifa`, and `krilla`. In v0.1 it covers static linear Cartesian 2D subplots and does not cover interactive GUI windows, 3D axes, or log/date scales.

## Install

```bash
pip install figline
```

## Usage

```python
import math
from figline import Figure

x = [i * 0.05 for i in range(200)]
y = [math.sin(v) for v in x]

fig = Figure(width=800, height=500, title="Sine Wave")
fig.line(x, y, label="sin(x)", width=1.8)
fig.xlabel("x (rad)")
fig.ylabel("amplitude")
fig.grid(True)
fig.legend(True)
fig.save("sine.png")
```

## v0.1 Benchmarks

Measured via `benchmarks/bench_figline.py` on Windows 11 x86_64, CPython 3.12.13, `numpy` 2.5.5 (1 warmup and 3 measured runs per workload in isolated subprocesses):

| Library | 200k line PNG (s) | 200k line PDF (s) | 100k scatter PNG (s) | 100x batch PNG (s) | Peak RSS (MB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `figline` (0.1.0, measured as `plotline`) | 0.0288 | 0.0091 | 0.0256 | 0.5645 | 49.63 |
| `matplotlib` (3.11.2, Agg) | 0.1053 | 0.0626 | 0.0796 | 40.2061 | 229.82 |

## v0.1 Limits

- Linear Cartesian 2D axes only; no logarithmic scales, twin axes, date tick formatters, polar projections, or 3D plots.
- Static `PNG`, `SVG`, and `PDF` exports only with three built-in colormaps (`viridis`, `plasma`, `gray`); no interactive GUI backend or TeX math parsing.
- Zero-copy ingestion applies to C-contiguous 1D and 2D NumPy `float64`, `float32`, and `int64` arrays via `PyBuffer`; strided views and Python sequences are copied into Rust buffers.

## Related

- [pdfline](https://github.com/DakshBhalala/pdfline) - Programmatic PDF builder backed by `parley` and `krilla`
- [sshline](https://github.com/DakshBhalala/sshline) - Synchronous and `asyncio` SSHv2 and SFTP client backed by `russh`
- [queueline](https://github.com/DakshBhalala/queueline) - Background task queue backed by `tokio`, WAL SQLite, and Redis
