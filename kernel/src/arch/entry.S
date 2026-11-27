.section .text
.global brizna_load_gdt
brizna_load_gdt:
    lgdt [rdi]
    push rsi
    lea rax, [rip + .Lreload_cs]
    push rax
    retfq
.Lreload_cs:
    mov ds, dx
    mov es, dx
    mov ss, dx
    ltr cx
    ret

.macro vector n, hardware_error=0
brizna_vector_\n:
    .if !\hardware_error
        push 0
    .endif
    push \n
    jmp brizna_interrupt_entry
.endm

.irp n, 0,1,2,3,4,5,6,7,9,15,16,18,19,20,22,23,24,25,26,27,28,31
    vector \n
.endr
.irp n, 8,10,11,12,13,14,17,21,29,30
    vector \n, 1
.endr

.global brizna_vector_32, brizna_vector_128, brizna_vector_129, brizna_vector_255
vector 32
vector 128
vector 129
vector 255

.global brizna_unexpected
brizna_unexpected:
    push 0
    push 254
    jmp brizna_interrupt_entry

brizna_interrupt_entry:
    cld
    push rax
    push rbx
    push rcx
    push rdx
    push rbp
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    mov rdi, rsp
    and rsp, -16
    call brizna_interrupt
    mov rsp, rax
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rbp
    pop rdx
    pop rcx
    pop rbx
    pop rax
    add rsp, 16
    iretq

.section .rodata
.balign 8
.global brizna_vectors
brizna_vectors:
.macro address n
    .quad brizna_vector_\n
.endm
.irp n, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31
    address \n
.endr
