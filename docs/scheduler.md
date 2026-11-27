# Scheduler

A periodic local-APIC interrupt saves the interrupted integer register
context and selects the next runnable process in round-robin order. The
timer count is defined in APIC ticks. The interrupt gate masks reentrancy
while dispatching. A yield uses the same selection rule as a timer.

The guest suite samples R12 from two separately loaded CPU-bound user
processes. Their entire loops increment R12 and pause. Each process
must show repeated progress across timer interrupts and after user
isolation faults, with no voluntary yield in either loop.

In idle the APIC timer continues advancing receive deadlines. Each wait
has one completion, with removal and register update occurring under the
same interrupt-gate dispatch. When a deadline wakes an idle process, the
timer selects a runnable user context before returning.
