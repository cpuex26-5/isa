//! The customasm ruledef of the ISA.

use std::fmt::Write as _;

use crate::format::SlotKind;
use crate::insn::{Arg, Candidate, Cond, Instruction, Operand, Range};
use crate::isa::{Bank, Isa};

/// The customasm ruledef of `isa`: the subruledefs `xreg` and `freg`, a rule per
/// instruction and per pseudo-instruction candidate, and the bank `text` at address 0.
///
/// The lines of an expansion use the instructions as such, not the pseudo-instructions
/// that override them: an overridden instruction has a second rule, named by [`bare`],
/// for them. Otherwise the expansions of `beq` and `bne`, each using the other, recur.
pub(crate) fn ruledef(isa: &Isa) -> String {
    let mut out = String::new();
    for (bank, name) in [(Bank::X, "xreg"), (Bank::F, "freg")] {
        let names = isa.registers.names(bank);
        let count = names.iter().map(|&(_, num)| num + 1).max().unwrap_or(1);
        let width = count.next_power_of_two().trailing_zeros();
        writeln!(out, "#subruledef {name} {{").unwrap();
        for (reg, num) in names {
            writeln!(out, "    {reg} => {num}`{width}").unwrap();
        }
        out.push_str("}\n");
    }
    out.push_str("#ruledef {\n");
    for insn in &isa.instructions {
        out.push_str(&rule(&insn.name, insn));
        if isa.overrides(&insn.name) {
            out.push_str(&rule(&bare(&insn.name), insn));
        }
    }
    for ps in &isa.pseudo {
        // The first candidate of an overriding pseudo-instruction is the instruction's rule.
        let skip = usize::from(isa.instruction(&ps.name).is_some());
        for cand in &ps.expand[skip..] {
            writeln!(out, "    {} => {{", pattern(&ps.name, &ps.operands)).unwrap();
            out.push_str(&expansion(isa, cand));
            out.push_str("    }\n");
        }
    }
    out.push_str("}\n#bankdef text { #addr 0, #outp 0 }\n");
    out
}

/// The name of the rule of an overridden instruction `name` as such.
fn bare(name: &str) -> String {
    format!("%{name}")
}

/// The rule of `insn` named `name`: its range check and its encoding.
fn rule(name: &str, insn: &Instruction) -> String {
    let mut out = String::new();
    writeln!(out, "    {} => {{", pattern(name, &insn.operands)).unwrap();
    if let Some(word) = insn.filler("imm") {
        let range = insn
            .range()
            .expect("an instruction with an immediate operand");
        let var = if word == "label" {
            out.push_str("        off = label - $\n");
            "off"
        } else {
            word
        };
        writeln!(out, "        {}", check(var, word, &range)).unwrap();
    }
    writeln!(out, "        $le({})", encoding(insn)).unwrap();
    out.push_str("    }\n");
    out
}

/// The body of a rule for a pseudo-instruction candidate: its conditions,
/// the values of `%hi` and `%lo`, and its lines in an `asm { }` block.
fn expansion(isa: &Isa, cand: &Candidate) -> String {
    let mut out = String::new();
    for cond in &cand.conds {
        let line = match *cond {
            Cond::Fits(word, range) => check(word, word, &range),
            Cond::Reaches { label, at, range } => {
                check(&format!("({label} - $ - {at})"), label, &range)
            }
            Cond::Word(word) => check(word, word, &Range::WORD),
        };
        writeln!(out, "        {line}").unwrap();
    }
    let mut locals = Vec::new();
    let mut texts = Vec::new();
    for line in &cand.lines {
        let insn = isa.instruction(&line.insn).expect("checked at load");
        let width = insn.range().map_or(0, |range| range.width);
        let mut args = line.args.iter().map(|a| arg(a, width, &mut locals));
        let mut next = || args.next().expect("checked at load");
        let args: Vec<String> = insn
            .operands
            .iter()
            .map(|&o| match o {
                Operand::Mem => format!("{}({})", next(), next()),
                _ => next(),
            })
            .collect();
        let name = match isa.overrides(&insn.name) {
            true => bare(&insn.name),
            false => insn.name.clone(),
        };
        texts.push(match args.is_empty() {
            true => name,
            false => format!("{name} {}", args.join(", ")),
        });
    }
    for local in locals {
        writeln!(out, "        {local}").unwrap();
    }
    // One block for all lines, so that `$` in each line is the address of that line.
    out.push_str("        asm {\n");
    for text in texts {
        writeln!(out, "            {text}").unwrap();
    }
    out.push_str("        }\n");
    out
}

/// An argument of an expansion line as written in an `asm { }` block. `%hi` and `%lo`
/// add to `locals` the variable they read; `width` is the immediate they go into.
fn arg(arg: &Arg, width: u32, locals: &mut Vec<String>) -> String {
    let (var, def) = match arg {
        Arg::Word(word) => return format!("{{{word}}}"),
        Arg::Lit(text) => return text.clone(),
        Arg::Hi(word) => {
            let lo = 32 - width;
            let def = format!("(({word} + {}) >> {lo})`{width}", 1i64 << (lo - 1));
            (format!("{word}_hi"), def)
        }
        Arg::Lo(word) => {
            let half = 1i64 << (width - 1);
            let def = format!("(({word} + {half}) & {}) - {half}", (1i64 << width) - 1);
            (format!("{word}_lo"), def)
        }
    };
    let local = format!("{var} = {def}");
    if !locals.contains(&local) {
        locals.push(local);
    }
    format!("{{{var}}}")
}

/// The pattern of a rule, such as `lw {rd: xreg}, {imm}({rs1: xreg})`.
fn pattern(name: &str, operands: &[Operand]) -> String {
    let params: Vec<String> = operands
        .iter()
        .map(|&o| match (o, o.bank()) {
            (Operand::Mem, _) => "{imm}({rs1: xreg})".to_owned(),
            (_, Some(Bank::X)) => format!("{{{o}: xreg}}"),
            (_, Some(Bank::F)) => format!("{{{o}: freg}}"),
            (_, None) => format!("{{{o}}}"),
        })
        .collect();
    match params.is_empty() {
        true => name.to_owned(),
        false => format!("{name} {}", params.join(",")),
    }
}

/// An `$assert` that `var` is in `range`, naming it `word` in the message.
fn check(var: &str, word: &str, range: &Range) -> String {
    let mut cond = format!("{var} >= {} && {var} < {}", range.start, range.end);
    let msg = match range.align {
        0 => format!("{word} must be in {range}"),
        align => {
            let unit = 1i64 << align;
            write!(cond, " && {var} % {unit} == 0").unwrap();
            format!("{word} must be a multiple of {unit} in {range}")
        }
    };
    format!("$assert({cond}, \"{msg}\")")
}

/// A bit of an instruction word.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bit {
    Fixed(bool),
    /// A bit of the register in the field filled by this operand word.
    Reg(&'static str),
    /// Bit `n` of the immediate.
    Imm(u32),
}

/// The instruction word as an expression, such as `imm[11:0] @ rs1 @ 0b000 @ rd @ 0b0010011`.
fn encoding(insn: &Instruction) -> String {
    let var = match insn.filler("imm") {
        Some("label") => "off",
        Some(word) => word,
        None => "",
    };
    let bits: Vec<Bit> = insn
        .format
        .slots
        .iter()
        .flat_map(|slot| (slot.lo..=slot.hi).rev().map(move |pos| (slot, pos)))
        .map(|(slot, pos)| match &slot.kind {
            _ if insn.mask & (1 << pos) != 0 => Bit::Fixed(insn.pattern & (1 << pos) != 0),
            SlotKind::Field(field) => Bit::Reg(insn.filler(field).expect("checked at load")),
            SlotKind::Imm(imm) => Bit::Imm(imm[(slot.hi - pos) as usize]),
        })
        .collect();
    let mut parts = Vec::new();
    let mut rest = &bits[..];
    while let Some(&first) = rest.first() {
        // The run of bits that `first` starts.
        let run = 1 + rest[1..]
            .iter()
            .zip(1..)
            .take_while(|&(&bit, k)| match (first, bit) {
                (Bit::Fixed(_), Bit::Fixed(_)) => true,
                (Bit::Reg(a), Bit::Reg(b)) => a == b,
                (Bit::Imm(hi), Bit::Imm(n)) => hi.checked_sub(k) == Some(n),
                _ => false,
            })
            .count();
        parts.push(match first {
            Bit::Fixed(_) => {
                let digits: String = rest[..run]
                    .iter()
                    .map(|&bit| if bit == Bit::Fixed(true) { '1' } else { '0' })
                    .collect();
                format!("0b{digits}")
            }
            Bit::Reg(word) => word.to_owned(),
            Bit::Imm(hi) => format!("{var}[{hi}:{}]", hi + 1 - run as u32),
        });
        rest = &rest[run..];
    }
    parts.join(" @ ")
}
