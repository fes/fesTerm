# fesTerm Android Activity lifecycle patch

Source: crates.io `winit` **0.30.13** (upstream commit
`e9809ef54b18499bb4f2cac945719ecc2a61061b`), registry checksum
`a6755fa58a9f8350bd1e472d4c3fcc25f824ec358933bba33306d0b63df5978d`.
The original Apache-2.0 license accompanies the source. The workspace selects
this copy through `[patch.crates-io]`. Production sources and build inputs
are retained. Upstream examples, integration tests and standalone docs are
omitted along with their manifest entries. The original manifest accompanies
the normalized build manifest.

On Android, `MainEvent::Destroy` exits the Activity's event loop and uses its
ordinary `LoopExiting` path. NativeActivity waits for `android_main` to return
before finishing destruction. A destroyed loop rejects further pumping. A
process slot permits the next Activity to create a loop only after the old
loop's Activity-bound fields have dropped. Other platforms keep the original
event-loop creation check.

Remove the patch once the pinned upstream Android backend supports orderly
Activity destruction and sequential loop creation. Revalidate real Activity
recreation with an active Files transfer when changing the pin.
