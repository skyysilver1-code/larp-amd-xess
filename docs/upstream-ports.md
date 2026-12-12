# Upstream fixes ported into xess-fg

## xess.31: the aim (ADS) hitch, larpcity/larp#3919

Aiming makes the title bring in many new buffers and textures at once; the
work before the next submission (the heap pass's buffer copies made on first
use, and one large late submission) leaves the GPU idle. Ported from
larpcity/larp main (not in any release yet):

| Upstream | What | How |
|---|---|---|
| 549b0dfc (#4178) | heap pass: cache published spans, skip unchanged slots | applied as is |
| da95d17e (#4726) | release a stale heap span snapshot on invalidation | applied as is |
| 8e8c8aaf (#5119) | buffer objects' uploaded copies placed in the layer's card heaps instead of committed one at a time | applied; its D3D12 device test in heaps.rs left out (the tests module differs) |
| e1a64d2c (#3326) | large late submissions split into closed groups so the GPU starts sooner (`host/sendprep.rs`) | applied; `execute_late` merged by hand (this fork has no `dlssfg::graphics_submitted`, so `send_late` does not call it) |

Not ported: #5664 and #5504 fix upstream's newer heap-pass gate (`HeapPass`
with `WHOLE_PASS`); this fork still has the older `admit_heap_pass_frame`,
which never blocks sibling recorders, so neither applies. iPixzl's
`pr/texture-residency-hitch` branch is unmerged and tested only on NVIDIA.
