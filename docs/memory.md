# Memory

The frame allocator represents the first 4 GiB of physical address space
with separate usable and free bitmaps. A frame enters the usable bitmap
only through a page-aligned Limine usable range. Frame zero is excluded.
The allocator leaves Limine's reclaimable ranges, active tables, kernel
and modules, firmware areas, MMIO and framebuffer untouched.

A process root starts with a blank lower half and inherits the boot root's
upper half. Brizna clears U/S on every inherited PML4 entry. The lower
half owns its user page tables and private frames. Mapping allocates
zeroed frames, rejects overlaps and reserves a permission mode of R, RW
or RX. Leaf changes invalidate the active TLB entry. An inactive root
cannot retain user translations because PCID is disabled. Empty branches
are pruned after unmapping. Destruction releases only the owned lower
half and root after switching to another CR3.

The bootstrap owns a supervisor-only 64 KiB mapped heap. It tracks
64-byte blocks, finds a contiguous span meeting alignment requirements,
and returns an explicit allocation token for deallocation. The allocator
can report fragmentation and exhaustion. It is accessed exclusively
from kernel context on the boot CPU.

The guest suite drains and refills the physical allocator, verifies heap
fragmentation and reuse, and switches CR3 between two roots that map the
same virtual address to different physical frames. It also checks
permission handling and frame counts after teardown.
