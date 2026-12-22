# Miggy1200 hardware fill diagnostics

`RTGFillTest` and `RTGFillTest8` exercise the legacy FPGA fill engine on a 720×480 test framebuffer. They overwrite VRAM. Run them with exclusive use of the test display. Run `RTGOff` afterward to return to native video.

Both applications forbid unsafe code. Open the active card with `Miggy1200RtgStatus::attach`, then call `test_rgb565_fill` or `test_indexed_fill`. The shared SDK checks the card ID, submits each DMA descriptor under a task-switch guard, limits polling to one million reads, and checks three freshly seeded words per bar before enabling the display. The indexed diagnostic also loads its palette.

| Result | Exit code |
| --- | ---: |
| All eight bars and the active display descriptor verified | 0 |
| Engine busy, timeout, pixel mismatch or display mismatch | 5 |
| Card unavailable | 20 |

On Miggy1200, the fill-capable image produced all eight horizontal bars in both modes. The everyday FPGA omits the legacy engine and both commands returned 5. Native macOS and Linux builds produced identical Hunks.

| Command | Hunk bytes | Median successful launch and draw from RAM |
| --- | ---: | ---: |
| RTGFillTest | 5,492 | 48.209 ms |
| RTGFillTest8 | 5,604 | 39.935 ms |
