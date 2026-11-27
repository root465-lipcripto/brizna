# Scheduler

A periodic local-APIC interrupt saves the interrupted integer register
context and selects the next runnable task in round-robin order. The timer
count is defined in APIC ticks. It is not calibrated as a wall clock.
The interrupt gate masks reentrancy while dispatching. Each bootstrap
worker has its own kernel stack.

The scheduler guest test samples two CPU-bound kernel tasks that never
yield. It verifies that both received multiple timer interrupts and made
progress before returning to the saved bootstrap context.
