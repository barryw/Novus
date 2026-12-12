# Novus guide

`main.tex` is the source for `novus-guide.pdf`.

Build from this directory with `latexmk -pdf -interaction=nonstopmode
-halt-on-error -outdir=build main.tex`, then copy `build/main.pdf` to
`novus-guide.pdf`. TeX Live or MacTeX with `latexmk` is required.

The guide covers the safe application path. NDK vector details remain in
generated `amiga-sys` Rustdoc, sourced from the installed NDK and reviewed
method signatures. A complete printable NDK reference should be generated
from that same metadata, not copied manually into this guide.
