//! `isa asm`: assembling with customasm and the ruledef of the ISA.

use std::fs;
use std::path::Path;

use anyhow::Context;
use customasm::{asm, diagn, util};

use crate::isa::Isa;
use crate::ruledef::ruledef;

/// The instruction memory: 64 KiB from address 0.
const IMEM_BYTES: usize = 64 * 1024;

/// The name of the ruledef in customasm's messages.
const RULEDEF: &str = "<isa>";

pub(crate) struct Output {
    pub(crate) bytes: Vec<u8>,
    /// customasm's annotated listing.
    pub(crate) listing: String,
}

/// Assembles `src`, called `name` in messages, with the ruledef of `isa`.
/// On failure, returns customasm's report as text.
pub(crate) fn assemble(isa: &Isa, name: &str, src: &str) -> Result<Output, String> {
    let mut report = diagn::Report::new();
    let mut files = util::FileServerMock::new();
    files.add(RULEDEF, ruledef(isa));
    files.add(name, src);
    let result = asm::assemble(
        &mut report,
        &asm::AssemblyOptions::new(),
        &mut files,
        &[RULEDEF, name],
    );
    if report.has_errors() {
        let mut text = Vec::new();
        report.print_all(&mut text, &files, false);
        return Err(String::from_utf8_lossy(&text).into_owned());
    }
    Ok(match result.output {
        Some(output) => Output {
            bytes: output.format_binary(&mut report),
            listing: output.format_annotated(
                &files,
                &util::FormatAnnotatedOptions {
                    base: 16,
                    addr_base: 16,
                    digits_per_group: 2,
                    display_labels: true,
                },
            ),
        },
        None => Output {
            bytes: Vec::new(),
            listing: String::new(),
        },
    })
}

/// One instruction word per line as `%08x`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    let (words, _) = bytes.as_chunks::<4>();
    words
        .iter()
        .map(|&w| format!("{:08x}\n", u32::from_le_bytes(w)))
        .collect()
}

/// Assembles `input`, writing `.bin`, `.hex` and `.lst` next to it.
pub(crate) fn run(isa: &Isa, input: &Path) -> anyhow::Result<()> {
    let src =
        fs::read_to_string(input).with_context(|| format!("cannot read {}", input.display()))?;
    let out = match assemble(isa, &input.display().to_string(), &src) {
        Ok(out) => out,
        Err(report) => {
            eprint!("{report}");
            anyhow::bail!("assembly failed");
        }
    };
    if out.bytes.len() > IMEM_BYTES {
        eprintln!(
            "warning: {} bytes exceed the {IMEM_BYTES}-byte instruction memory",
            out.bytes.len()
        );
    }
    let write = |ext: &str, contents: &[u8]| {
        let path = input.with_extension(ext);
        fs::write(&path, contents).with_context(|| format!("cannot write {}", path.display()))
    };
    write("bin", &out.bytes)?;
    write("hex", hex(&out.bytes).as_bytes())?;
    write("lst", out.listing.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(src: &str) -> Vec<u32> {
        let out =
            assemble(&Isa::embedded().unwrap(), "test.s", src).unwrap_or_else(|e| panic!("{e}"));
        let (words, _) = out.bytes.as_chunks::<4>();
        words.iter().map(|&w| u32::from_le_bytes(w)).collect()
    }

    fn error(src: &str) -> String {
        assemble(&Isa::embedded().unwrap(), "test.s", src)
            .err()
            .expect("assembled")
    }

    #[test]
    fn golden() {
        let src = include_str!("../tests/golden/all.s");
        let out =
            assemble(&Isa::embedded().unwrap(), "all.s", src).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hex(&out.bytes), include_str!("../tests/golden/all.hex"));
    }

    #[test]
    fn range_errors() {
        assert!(error("addi a0, a0, 2048").contains("imm must be in [-2048, 2048)"));
        assert!(error("slli a0, a0, -1").contains("shamt must be in [0, 32)"));
        assert!(error("lui a0, -1").contains("uimm must be in [0, 1048576)"));
        assert!(error("beq x0, x0, 5").contains("label must be a multiple of 2 in [-4096, 4096)"));
    }

    #[test]
    fn li() {
        for (imm, expected) in [
            ("0x7ff", &[0x7ff00513][..]),
            ("0x800", &[0x00001537, 0x80050513]),
            ("-2048", &[0x80000513]),
            ("-2049", &[0xfffff537, 0x7ff50513]),
            ("0x12345fff", &[0x12346537, 0xfff50513]),
            ("0xffff0000", &[0xffff0537, 0x00050513]),
            ("0xffffffff", &[0x00000537, 0xfff50513]),
        ] {
            assert_eq!(words(&format!("li a0, {imm}")), expected, "{imm}");
        }
        assert_eq!(words("li a0, end\nend:"), [0x00400513]);
        assert!(error("li a0, 0x100000000").contains("imm must be in [-2147483648, 4294967296)"));
    }

    #[test]
    fn pseudos() {
        assert_eq!(words("la a0, end\nend:"), [0x00000537, 0x00850513]);
        assert_eq!(words("nop"), [0x00000013]);
        assert_eq!(words("mv a0, a1"), [0x00058513]);
        assert_eq!(words("ret"), [0x00008067]);
        assert_eq!(words("back:\n nop\n j back"), [0x00000013, 0xffdff06f]);
        assert_eq!(words("call f\nf:"), [0x004000ef]);
        assert_eq!(words("fmv fa0, fa1"), [0x20b58553]);
        assert_eq!(words("fneg fa0, fa1"), [0x20b59553]);
        assert_eq!(words("fabs fa0, fa1"), [0x20b5a553]);
    }
}
