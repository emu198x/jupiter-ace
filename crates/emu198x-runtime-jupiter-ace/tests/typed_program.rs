//! Words defined in one go all arrive whole, through the real ROM
//! (emu198x/emu198x#3211).

use emu198x_runtime_jupiter_ace::JupiterAceRuntime;
use emu198x_shell::{
    FamilyRuntime, FirmwareOverrides, HeadlessSession, ScriptObservation, ScriptStep, build_variant,
};

/// Each long word is slow to compile, and the word after it used to lose its
/// first characters.
const WORDS: [(&str, usize); 6] = [
    ("ZQA", 0),
    ("ZQB", 90),
    ("ZQC", 0),
    ("ZQD", 45),
    ("ZQE", 180),
    ("ZQF", 0),
];

#[test]
#[ignore = "FIXTURE: needs the Jupiter Ace ROM in ~/.emu198x/roms — run with --ignored"]
fn words_typed_in_one_go_are_all_defined() {
    let model = JupiterAceRuntime::model_from_id("jupiter-ace-16k").expect("model");
    let runtime =
        build_variant::<JupiterAceRuntime>(model, &FirmwareOverrides::none()).expect("system ROM");
    let ticks = runtime.native_frame_ticks();
    let mut session = HeadlessSession::new(runtime, ticks);
    session.run_frames(300).expect("boots");
    let text = WORDS
        .iter()
        .map(|(name, length)| format!(": {name} {};\n", "1 2 3 ".repeat(length / 6)))
        .collect();
    ScriptStep::TypeString {
        text,
        hold_frames: None,
        settle_frames: Some(300),
    }
    .execute_collect(&mut session)
    .expect("types");

    let memory = (ScriptStep::MemoryRead {
        addr: 0,
        len: 0x1_0000,
    })
    .execute_collect(&mut session)
    .expect("reads");
    let Some(ScriptObservation::MemoryRead { bytes, .. }) = memory else {
        panic!("no memory came back");
    };
    let missing: Vec<&str> = WORDS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| {
            // The dictionary marks the last letter of a name with its top bit.
            let mut entry = name.as_bytes().to_vec();
            entry[2] |= 0x80;
            !bytes.windows(3).any(|window| window == entry)
        })
        .collect();
    assert!(missing.is_empty(), "words not defined: {missing:?}");
}
