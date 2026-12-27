//! Instructions, pseudo-instructions and their operands.

use std::fmt;

use serde::{Deserialize, Deserializer};

use crate::format::{Format, SlotKind, parse_bits};
use crate::isa::{Bank, Error, Registers};

/// An operand in `asm`: one word of the operand vocabulary.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Operand {
    Rd,
    Rs1,
    Rs2,
    Fd,
    Fs1,
    Fs2,
    Imm,
    Uimm,
    Shamt,
    /// A code address, encoded relative to pc.
    Label,
    /// A code address, encoded as is.
    Target,
    /// `imm(rs1)`
    Mem,
}

impl Operand {
    const ALL: [Operand; 12] = [
        Operand::Rd,
        Operand::Rs1,
        Operand::Rs2,
        Operand::Fd,
        Operand::Fs1,
        Operand::Fs2,
        Operand::Imm,
        Operand::Uimm,
        Operand::Shamt,
        Operand::Label,
        Operand::Target,
        Operand::Mem,
    ];

    /// The names this operand is written with, each with the field it fills
    /// (`rd`, `rs1`, `rs2` or `imm`).
    pub(crate) fn words(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Operand::Rd => &[("rd", "rd")],
            Operand::Rs1 => &[("rs1", "rs1")],
            Operand::Rs2 => &[("rs2", "rs2")],
            Operand::Fd => &[("fd", "rd")],
            Operand::Fs1 => &[("fs1", "rs1")],
            Operand::Fs2 => &[("fs2", "rs2")],
            Operand::Imm => &[("imm", "imm")],
            Operand::Uimm => &[("uimm", "imm")],
            Operand::Shamt => &[("shamt", "imm")],
            Operand::Label => &[("label", "imm")],
            Operand::Target => &[("target", "imm")],
            Operand::Mem => &[("imm", "imm"), ("rs1", "rs1")],
        }
    }

    fn parse(s: &str) -> Option<Operand> {
        Operand::ALL.into_iter().find(|o| o.to_string() == s)
    }
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Operand::Mem => f.write_str("imm(rs1)"),
            _ => f.write_str(self.words()[0].0),
        }
    }
}

/// Deserializes `asm` such as `"rd, imm(rs1)"`.
fn operands<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Operand>, D::Error> {
    let asm = String::deserialize(d)?;
    if asm.is_empty() {
        return Ok(Vec::new());
    }
    asm.split(',')
        .map(|word| {
            let word = word.trim();
            Operand::parse(word)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown operand `{word}`")))
        })
        .collect()
}

/// The values an immediate accepts: multiples of `2^align` in `[start, end)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Range {
    pub(crate) signed: bool,
    pub(crate) width: u32,
    pub(crate) align: u32,
    pub(crate) start: i64,
    pub(crate) end: i64,
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "[{}, {})", self.start, self.end)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawInstruction {
    name: String,
    enc: String,
    #[serde(deserialize_with = "operands")]
    asm: Vec<Operand>,
    desc: String,
    op: String,
}

pub(crate) struct Instruction {
    pub(crate) name: String,
    pub(crate) format: Format,
    /// The bits fixed by `enc`.
    pub(crate) mask: u32,
    /// The values of the bits in `mask`.
    pub(crate) pattern: u32,
    pub(crate) operands: Vec<Operand>,
    pub(crate) desc: String,
    pub(crate) op: String,
}

impl Instruction {
    pub(crate) fn new(raw: RawInstruction, formats: &[Format]) -> Result<Instruction, Error> {
        let at = format!("instruction {}", raw.name);
        let err = |msg: String| Error::Invalid {
            at: at.clone(),
            msg,
        };

        let mut tokens = raw.enc.split_whitespace();
        let name = tokens.next().unwrap_or_default();
        let format = formats
            .iter()
            .find(|f| f.name == name)
            .ok_or_else(|| err(format!("unknown format `{name}`")))?;
        let (mut mask, mut pattern) = (0, 0);
        for token in tokens {
            let (key, value) = token
                .split_once('=')
                .ok_or_else(|| err(format!("expected `field=bits`, found `{token}`")))?;
            // Instruction bits that `value` fills, from its first digit.
            let positions: Vec<u32> =
                match key.strip_prefix("imm[").and_then(|s| s.strip_suffix(']')) {
                    Some(spec) => parse_bits(spec)
                        .ok_or_else(|| err(format!("malformed `{key}`")))?
                        .into_iter()
                        .map(|bit| {
                            format
                                .imm_pos(bit)
                                .ok_or_else(|| err(format!("format {name} has no imm[{bit}]")))
                        })
                        .collect::<Result<_, _>>()?,
                    None => {
                        let slot = format
                            .field(key)
                            .ok_or_else(|| err(format!("format {name} has no field `{key}`")))?;
                        (slot.lo..=slot.hi).rev().collect()
                    }
                };
            if value.len() != positions.len() || !value.bytes().all(|c| c == b'0' || c == b'1') {
                return Err(err(format!(
                    "`{key}` takes {} binary digits, found `{value}`",
                    positions.len()
                )));
            }
            for (pos, digit) in positions.into_iter().zip(value.bytes()) {
                mask |= 1 << pos;
                pattern |= u32::from(digit == b'1') << pos;
            }
        }

        let insn = Instruction {
            name: raw.name,
            format: format.clone(),
            mask,
            pattern,
            operands: raw.asm,
            desc: raw.desc,
            op: raw.op,
        };
        for slot in &insn.format.slots {
            let field = match &slot.kind {
                SlotKind::Field(field) => field,
                SlotKind::Imm(_) => "imm",
            };
            if insn.mask & slot.mask() != slot.mask() && insn.filler(field).is_none() {
                return Err(err(format!("`{field}` is neither fixed nor an operand")));
            }
        }
        // Each operand needs bits that `enc` leaves free.
        let free = |field: &str| {
            insn.format.slots.iter().any(|slot| {
                let named = match &slot.kind {
                    SlotKind::Field(f) => f == field,
                    SlotKind::Imm(_) => field == "imm",
                };
                named && insn.mask & slot.mask() != slot.mask()
            })
        };
        if let Some(&(word, _)) = insn
            .operands
            .iter()
            .flat_map(|o| o.words())
            .find(|&&(_, field)| !free(field))
        {
            return Err(err(format!("`{word}` fills no free bits")));
        }
        let bits = insn.free_imm_bits();
        if let (Some(&lo), Some(&hi)) = (bits.iter().min(), bits.iter().max())
            && hi - lo + 1 != bits.len() as u32
        {
            return Err(err("the free bits of `imm` are not contiguous".to_owned()));
        }
        Ok(insn)
    }

    /// The operand name that fills `field` (`rd`, `rs1`, `rs2` or `imm`).
    pub(crate) fn filler(&self, field: &str) -> Option<&'static str> {
        self.operands
            .iter()
            .flat_map(|o| o.words())
            .find(|&&(_, f)| f == field)
            .map(|&(word, _)| word)
    }

    /// The value of `field` if `enc` fixes all its bits.
    pub(crate) fn field(&self, name: &str) -> Option<u32> {
        let slot = self.format.field(name)?;
        let mask = slot.mask();
        (self.mask & mask == mask).then(|| (self.pattern & mask) >> slot.lo)
    }

    /// The immediate bits that `enc` does not fix.
    fn free_imm_bits(&self) -> Vec<u32> {
        self.format
            .slots
            .iter()
            .flat_map(|slot| match &slot.kind {
                SlotKind::Imm(bits) => bits
                    .iter()
                    .enumerate()
                    .filter(|&(k, _)| self.mask & (1 << (slot.hi - k as u32)) == 0)
                    .map(|(_, &bit)| bit)
                    .collect(),
                SlotKind::Field(_) => Vec::new(),
            })
            .collect()
    }

    /// The values the immediate operand accepts.
    pub(crate) fn range(&self) -> Option<Range> {
        let word = self.filler("imm")?;
        let free = self.free_imm_bits();
        let (lo, hi) = (*free.iter().min()?, *free.iter().max()?);
        let signed = matches!(word, "imm" | "label");
        let (start, end) = if signed {
            (-(1 << hi), 1 << hi)
        } else {
            (0, 1 << (hi + 1))
        };
        Some(Range {
            signed,
            width: hi + 1,
            align: lo,
            start,
            end,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawPseudo {
    name: String,
    #[serde(deserialize_with = "operands")]
    asm: Vec<Operand>,
    desc: String,
    op: String,
    expand: Vec<Vec<String>>,
}

/// A pseudo-instruction, its expansion checked against the instructions.
pub(crate) struct Pseudo {
    pub(crate) name: String,
    pub(crate) operands: Vec<Operand>,
    pub(crate) desc: String,
    pub(crate) op: String,
    /// In increasing length; the shortest whose `conds` hold is used. Named after an
    /// instruction, it overrides the instruction, which is then its first candidate.
    pub(crate) expand: Vec<Candidate>,
}

pub(crate) struct Candidate {
    pub(crate) lines: Vec<Line>,
    /// Without duplicates, in order of first use.
    pub(crate) conds: Vec<Cond>,
}

/// A condition for choosing a candidate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cond {
    /// The operand `word`, passed to an instruction as is, is in the range.
    Fits(&'static str, Range),
    /// The offset of `label` from the line `at` bytes into the candidate is in `range`.
    Reaches {
        label: &'static str,
        at: u32,
        range: Range,
    },
    /// The operand `word`, split by `%hi` and `%lo`, is in [`Range::WORD`].
    Word(&'static str),
}

/// A line of an expansion, such as `lui rd, %hi(imm)`.
pub(crate) struct Line {
    /// As written in `isa.toml`.
    pub(crate) text: String,
    /// The mnemonic of an entry of `instructions`.
    pub(crate) insn: String,
    /// One per word of the instruction's operands: `imm(rs1)` takes two.
    pub(crate) args: Vec<Arg>,
}

pub(crate) enum Arg {
    /// An operand of the pseudo-instruction, by its word (`rd`, `imm`, `label`, …).
    Word(&'static str),
    /// A register, a number or an address written as is, such as `x0`, `-1` or `$ + 8`.
    Lit(String),
    /// `%hi(word)`
    Hi(&'static str),
    /// `%lo(word)`
    Lo(&'static str),
}

/// What an operand word takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Reg(Bank),
    Num,
    Label,
}

impl Operand {
    /// The register bank: `X` for rd, rs1, rs2; `F` for fd, fs1, fs2.
    pub(crate) fn bank(self) -> Option<Bank> {
        match self {
            Operand::Rd | Operand::Rs1 | Operand::Rs2 => Some(Bank::X),
            Operand::Fd | Operand::Fs1 | Operand::Fs2 => Some(Bank::F),
            _ => None,
        }
    }

    /// The words of this operand, each with what it takes.
    fn kinds(self) -> impl Iterator<Item = (&'static str, Kind)> {
        self.words().iter().map(move |&(word, field)| {
            let kind = match (self, self.bank()) {
                (_, Some(bank)) => Kind::Reg(bank),
                (Operand::Mem, None) if field == "rs1" => Kind::Reg(Bank::X),
                (Operand::Label | Operand::Target, None) => Kind::Label,
                _ => Kind::Num,
            };
            (word, kind)
        })
    }
}

impl Range {
    /// Any 32-bit value, signed or unsigned: what `%hi` and `%lo` accept.
    pub(crate) const WORD: Range = Range {
        signed: false,
        width: 32,
        align: 0,
        start: -(1 << 31),
        end: 1 << 32,
    };
}

impl Pseudo {
    pub(crate) fn new(
        raw: RawPseudo,
        instructions: &[Instruction],
        registers: &Registers,
    ) -> Result<Pseudo, Error> {
        let at = format!("pseudo {}", raw.name);
        let err = |msg: String| Error::Invalid {
            at: at.clone(),
            msg,
        };
        let words: Vec<(&'static str, Kind)> = raw.asm.iter().flat_map(|o| o.kinds()).collect();

        let mut expand = Vec::new();
        for texts in &raw.expand {
            let mut lines = Vec::new();
            let mut conds = Vec::new();
            let (mut his, mut los) = (Vec::new(), Vec::new());
            for (k, text) in texts.iter().enumerate() {
                let (line, insn) =
                    Line::parse(text, &words, instructions, registers).map_err(&err)?;
                let range = || {
                    insn.range()
                        .expect("an instruction with an immediate operand")
                };
                for arg in &line.args {
                    let cond = match *arg {
                        Arg::Word(w) if words.contains(&(w, Kind::Num)) => Cond::Fits(w, range()),
                        Arg::Word(w) if words.contains(&(w, Kind::Label)) => Cond::Reaches {
                            label: w,
                            // Each line is a 4-byte instruction.
                            at: 4 * k as u32,
                            range: range(),
                        },
                        Arg::Hi(w) => {
                            his.push(range());
                            Cond::Word(w)
                        }
                        Arg::Lo(w) => {
                            los.push(range());
                            Cond::Word(w)
                        }
                        _ => continue,
                    };
                    if !conds.contains(&cond) {
                        conds.push(cond);
                    }
                }
                lines.push(line);
            }
            let split = his.iter().all(|h| !h.signed)
                && los.iter().all(|l| l.signed)
                && his
                    .iter()
                    .all(|h| los.iter().all(|l| h.width + l.width == 32));
            if !split {
                return Err(err("%hi and %lo must split 32 bits".to_owned()));
            }
            expand.push(Candidate { lines, conds });
        }

        if !expand
            .windows(2)
            .all(|w| w[0].lines.len() < w[1].lines.len())
        {
            return Err(err("candidates must grow in length".to_owned()));
        }
        let (last, others) = expand
            .split_last_mut()
            .ok_or_else(|| err("no candidate".to_owned()))?;
        // The last candidate is used whenever the others are not: its lines themselves
        // check the operands they take as is.
        last.conds.retain(|c| matches!(c, Cond::Word(_)));
        if let Some(k) = others.iter().position(|c| c.conds.is_empty()) {
            return Err(err(format!("candidate {} has no condition", k + 1)));
        }
        if let Some(insn) = instructions.iter().find(|insn| insn.name == raw.name) {
            let itself = match &expand[0].lines[..] {
                [line] => {
                    line.insn == insn.name
                        && line.args.len() == words.len()
                        && line
                            .args
                            .iter()
                            .zip(&words)
                            .all(|(arg, &(word, _))| matches!(*arg, Arg::Word(w) if w == word))
                }
                _ => false,
            };
            if raw.asm != insn.operands || !itself {
                return Err(err(
                    "overriding an instruction, it takes the same operands and has the instruction as its first candidate"
                        .to_owned(),
                ));
            }
        }
        Ok(Pseudo {
            name: raw.name,
            operands: raw.asm,
            desc: raw.desc,
            op: raw.op,
            expand,
        })
    }
}

impl Line {
    /// Parses `text`, returning the line and the instruction it uses.
    fn parse<'a>(
        text: &str,
        words: &[(&'static str, Kind)],
        instructions: &'a [Instruction],
        registers: &Registers,
    ) -> Result<(Line, &'a Instruction), String> {
        let (mnemonic, rest) = text.split_once(' ').unwrap_or((text, ""));
        let insn = instructions
            .iter()
            .find(|insn| insn.name == mnemonic)
            .ok_or_else(|| format!("unknown instruction `{mnemonic}`"))?;
        let parts: Vec<&str> = match rest.trim() {
            "" => Vec::new(),
            rest => rest.split(',').map(str::trim).collect(),
        };
        if parts.len() != insn.operands.len() {
            return Err(format!(
                "`{mnemonic}` takes {} operands",
                insn.operands.len()
            ));
        }
        let mut args = Vec::new();
        for (&operand, part) in insn.operands.iter().zip(parts) {
            let pieces = match operand {
                Operand::Mem => {
                    let (imm, base) = part
                        .strip_suffix(')')
                        .and_then(|p| p.split_once('('))
                        .ok_or_else(|| format!("expected `imm(rs1)`, found `{part}`"))?;
                    vec![imm.trim(), base.trim()]
                }
                _ => vec![part],
            };
            for ((_, kind), piece) in operand.kinds().zip(pieces) {
                args.push(Arg::parse(piece, kind, words, registers)?);
            }
        }
        let line = Line {
            text: text.to_owned(),
            insn: insn.name.clone(),
            args,
        };
        Ok((line, insn))
    }
}

impl Arg {
    /// Parses `piece` written where an operand word of `kind` goes.
    fn parse(
        piece: &str,
        kind: Kind,
        words: &[(&'static str, Kind)],
        registers: &Registers,
    ) -> Result<Arg, String> {
        let word = |w: &str| words.iter().copied().find(|&(x, _)| x == w);
        match kind {
            Kind::Reg(bank) => match word(piece) {
                Some((w, k)) if k == kind => Ok(Arg::Word(w)),
                None if registers.names(bank).iter().any(|(name, _)| name == piece) => {
                    Ok(Arg::Lit(piece.to_owned()))
                }
                _ => Err(format!("`{piece}` is not {}", bank.noun())),
            },
            Kind::Num => {
                if let Some((w, Kind::Num)) = word(piece) {
                    return Ok(Arg::Word(w));
                }
                let split = |prefix: &str| {
                    piece
                        .strip_prefix(prefix)
                        .and_then(|s| s.strip_suffix(')'))
                        .and_then(word)
                        .filter(|&(_, k)| matches!(k, Kind::Num | Kind::Label))
                        .map(|(w, _)| w)
                };
                if let Some(w) = split("%hi(") {
                    Ok(Arg::Hi(w))
                } else if let Some(w) = split("%lo(") {
                    Ok(Arg::Lo(w))
                } else if piece.parse::<i64>().is_ok() {
                    Ok(Arg::Lit(piece.to_owned()))
                } else {
                    Err(format!("`{piece}` is not an immediate"))
                }
            }
            Kind::Label => {
                // `$`, `$ + n` or `$ - n`: an address relative to the line.
                let here = piece.strip_prefix('$').map(str::trim).is_some_and(|rest| {
                    rest.is_empty()
                        || rest
                            .strip_prefix(['+', '-'])
                            .is_some_and(|n| n.trim().parse::<u32>().is_ok())
                });
                match word(piece) {
                    Some((w, Kind::Label)) => Ok(Arg::Word(w)),
                    _ if here => Ok(Arg::Lit(piece.to_owned())),
                    _ => Err(format!("`{piece}` is neither `label` nor `$ + n`")),
                }
            }
        }
    }
}
