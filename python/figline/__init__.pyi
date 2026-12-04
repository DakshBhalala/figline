import os
from collections.abc import Sequence
from typing import Any, Literal

Color = str | tuple[int, int, int] | tuple[int, int, int, int]
ColormapName = Literal["viridis", "plasma", "gray"]

class PlotError(Exception): ...
class DataError(PlotError): ...
class RenderError(PlotError): ...

class Axes:
    def line(
        self,
        x: Any,
        y: Any,
        label: str | None = None,
        color: Color | None = None,
        width: float = 1.5,
    ) -> None: ...
    def scatter(
        self,
        x: Any,
        y: Any,
        label: str | None = None,
        color: Color | None = None,
        size: float = 3.5,
        alpha: float = 1.0,
    ) -> None: ...
    def bar(
        self,
        labels: Sequence[str],
        heights: Any,
        label: str | None = None,
        color: Color | None = None,
    ) -> None: ...
    def hist(
        self,
        values: Any,
        bins: int = 20,
        label: str | None = None,
        color: Color | None = None,
    ) -> None: ...
    def heatmap(
        self,
        matrix: Any,
        cmap: ColormapName = "viridis",
        colorbar: bool = True,
    ) -> None: ...
    def title(self, text: str) -> None: ...
    def xlabel(self, text: str) -> None: ...
    def ylabel(self, text: str) -> None: ...
    def xlim(self, min: float, max: float) -> None: ...
    def ylim(self, min: float, max: float) -> None: ...
    def grid(self, enabled: bool) -> None: ...
    def legend(self, enabled: bool) -> None: ...

class Figure:
    def __init__(
        self,
        width: int = 800,
        height: int = 500,
        dpi: float = 100.0,
        rows: int = 1,
        cols: int = 1,
        title: str | None = None,
        bg: str = "#ffffff",
    ) -> None: ...
    def axes(self, row: int = 0, col: int = 0) -> Axes: ...
    def line(
        self,
        x: Any,
        y: Any,
        label: str | None = None,
        color: Color | None = None,
        width: float = 1.5,
    ) -> None: ...
    def scatter(
        self,
        x: Any,
        y: Any,
        label: str | None = None,
        color: Color | None = None,
        size: float = 3.5,
        alpha: float = 1.0,
    ) -> None: ...
    def bar(
        self,
        labels: Sequence[str],
        heights: Any,
        label: str | None = None,
        color: Color | None = None,
    ) -> None: ...
    def hist(
        self,
        values: Any,
        bins: int = 20,
        label: str | None = None,
        color: Color | None = None,
    ) -> None: ...
    def heatmap(
        self,
        matrix: Any,
        cmap: ColormapName = "viridis",
        colorbar: bool = True,
    ) -> None: ...
    def title(self, text: str) -> None: ...
    def xlabel(self, text: str) -> None: ...
    def ylabel(self, text: str) -> None: ...
    def xlim(self, min: float, max: float) -> None: ...
    def ylim(self, min: float, max: float) -> None: ...
    def grid(self, enabled: bool) -> None: ...
    def legend(self, enabled: bool) -> None: ...
    def to_png(self) -> bytes: ...
    def to_svg(self) -> str: ...
    def to_pdf(self) -> bytes: ...
    def save(self, path: str | os.PathLike[str]) -> None: ...
