; Every instruction of isa.toml. After changing this file, run gen.sh to regenerate all.hex.
back:
	add a0, a1, a2
	sub a0, a1, a2
	sll a0, a1, a2
	slt a0, a1, a2
	sltu a0, a1, a2
	xor a0, a1, a2
	srl a0, a1, a2
	sra a0, a1, a2
	or a0, a1, a2
	and a0, a1, a2
	addi a0, a1, -16
	slti a0, a1, -16
	sltiu a0, a1, -16
	xori a0, a1, -16
	ori a0, a1, -16
	andi a0, a1, -16
	slli a0, a1, 3
	srli a0, a1, 3
	srai a0, a1, 3
	lui a0, 0x12345
	auipc a0, 0x12345
	lw a0, 12(sp)
	sw a2, 12(sp)
	beq a1, a2, back
	beq a1, a2, fwd
	bne a1, a2, back
	bne a1, a2, fwd
	blt a1, a2, back
	blt a1, a2, fwd
	bge a1, a2, back
	bge a1, a2, fwd
	jal a0, back
	jal a0, fwd
	jalr a0, 12(sp)
	ebreak
	fadd fa0, fa1, fa2
	fsub fa0, fa1, fa2
	fmul fa0, fa1, fa2
	fdiv fa0, fa1, fa2
	fsqrt fa0, fa1
	fsgnj fa0, fa1, fa2
	fsgnjn fa0, fa1, fa2
	fsgnjx fa0, fa1, fa2
	fmin fa0, fa1, fa2
	fmax fa0, fa1, fa2
	feq a0, fa1, fa2
	flt a0, fa1, fa2
	fle a0, fa1, fa2
	fcvt.w.s a0, fa1
	fcvt.s.w fa0, a1
	fmv.x.w a0, fa1
	fmv.w.x fa0, a1
	flw fa0, 12(sp)
	fsw fa2, 12(sp)
fwd:
