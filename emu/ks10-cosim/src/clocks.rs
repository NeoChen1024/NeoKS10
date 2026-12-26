//! Short programs and the clocks between their instructions, by hand from the
//! diagram of the stages (docs/core.md, "Waits and bypasses", form 2). An
//! instruction in D at clock 0 is in A at 1, M at 2, X at 3 and W at 4.
//!
//! The comparison of the results does not see a wait that is not necessary;
//! this test does.

use ks10_core_pl::state::State;
use ks10_core_soft::Machine;
use pdp10::{Half, W36};

use crate::bench::{Bench, Cause, Run};
use crate::plain_pair;

const NEXT: u64 = 1;
/// D after W of the writer of the AC, without a bypass.
const AFTER_W: u64 = 5;
/// The address adder in A after X of the writer of the AC.
const TO_ADDRESS: u64 = 3;
/// An operand that the writer has only in W.
const LATE: u64 = 2;
/// F after W of a jump or a skip for which the fetch was wrong, then D.
const WRONG: u64 = 6;
/// F after D of the jump.
const AFTER_D: u64 = 2;
/// The fetch looks in the page table: the address was not known before.
const LOOK: u64 = 1;
/// F after W of an instruction that changes the executive state, then D.
const AFTER_SERIAL: u64 = 6 + LOOK;
/// D after X of a pass that gives D something.
const PASS: u64 = 4;
/// D after M of a pass that gives D a word: of an indirect address, an XCT or
/// a byte pointer.
const WORD: u64 = 3;
/// The older instructions in X and W, when M finds that the page table does
/// not have the page.
const TO_REFILL: u64 = 2;
/// The address, the read, the check, the second page, and M reads again.
const REFILL: u64 = 5;
const NOP: u64 = 0o300000_000000; // CAI

/// The memory for the operands. AC 17 is 2100, AC 16 is
/// 200000,,0, AC 10 is 24, and the other ACs are 0.
/// EBR and UBR are 5000: the words 41, 5056 and 5430 are for the UUOs and
/// the interrupt.
const DATA: [(u32, u64); 15] = [
    (0o2012, 0o000600_002000), // the last byte of a word
    (0o2105, 0o1001),
    (0o2011, 0o1002),
    (0o5056, 0o264000_001002),
    (0o41, NOP),
    (0o5430, 0o1002),
    (0o2000, 0o2001),
    (0o2001, NOP),
    (0o2002, 0o300600_002000), // a byte pointer
    (0o2100, 0o1002),
    (0o2003, 0),
    (0o2006, 0o202600_000000), // 3.0
    (0o2007, 0),
    (0o5421, NOP),
    (0o7000, plain_pair(0)), // the page table of the pages 0 and 1
];

/// A name, the instructions, and the clocks between them.
type Program = (&'static str, &'static [u64], &'static [u64]);

const PROGRAMS: &[Program] = &[
    (
        "the ACs of the operands do not wait",
        &[
            0o201040_000005, // MOVEI 1,5
            0o271040_000001, // ADDI 1,1
            0o202040_002003, // MOVEM 1,2003
            0o270140_000001, // ADD 3,1
            0o271140_000001, // ADDI 3,1
            0o270200_000003, // ADD 4,3
            0o271300_000001, // ADDI 6,1
        ],
        &[NEXT, NEXT, NEXT, NEXT, NEXT, NEXT],
    ),
    (
        "an index register: MOVEI 1,5 / MOVE 2,2000(1)",
        &[0o201040_000005, 0o200101_002000],
        &[TO_ADDRESS],
    ),
    (
        "the same with a CAI between them",
        &[0o201040_000005, NOP, 0o200101_002000],
        &[NEXT, TO_ADDRESS - 1],
    ),
    (
        "an AC that a store writes: MOVEM 1,2 / MOVE 5,2",
        &[0o202040_000002, 0o200240_000002],
        &[LATE],
    ),
    (
        "the same with MOVE 3,4 between them",
        &[0o202040_000002, 0o200140_000004, 0o200240_000002],
        &[NEXT, NEXT],
    ),
    (
        "two writes: MOVEI 0,0 / ADDB 1,2 / MOVEI 3,0",
        &[0o201000_000000, 0o273040_000002, 0o201140_000000],
        &[NEXT + 1, NEXT],
    ),
    (
        "the E of an indexed store can be the index: MOVEM 1,2000(7) / MOVE 3,2000(6)",
        &[0o202047_002000, 0o200146_002000],
        &[NEXT + 1],
    ),
    (
        "two double words need the AC file: MOVEI 1,5 / DMOVEM 1,2004",
        &[0o201040_000005, 0o124040_002004],
        &[AFTER_W],
    ),
    (
        "a jump to Y: JRST 1001",
        &[0o254000_001001, 0o201040_000005],
        &[AFTER_D],
    ),
    (
        "a jump with an index register: JRST 1001(1)",
        &[0o254001_001001, 0o201040_000005],
        &[WRONG],
    ),
    (
        "JRSTF 1002(1)",
        &[NOP, 0o254101_001002, NOP],
        &[NEXT, AFTER_SERIAL],
    ),
    (
        "JRSTF @2011",
        &[NOP, 0o254120_002011, NOP],
        &[NEXT + WORD, AFTER_SERIAL],
    ),
    (
        "an index register that SPM 15 writes in its last pass",
        &[0o702340_000015, 0o200117_002000],
        &[AFTER_SERIAL],
    ),
    (
        "a function of the APR: WRAPR 0, then a read of the state: CONSO 0",
        &[NOP, 0o700200_000000, 0o700340_000000, NOP],
        &[NEXT, AFTER_SERIAL, NEXT],
    ),
    (
        "SPM 2010, LPMR 2010",
        &[NOP, 0o702340_002010, 0o702740_002010, NOP],
        &[NEXT + 2, NEXT + 2, AFTER_SERIAL],
    ),
    (
        "LUUO: the store of E at 40, then the CAI at 41",
        &[NOP, 0o001040_002000, NOP],
        &[NEXT + 2 + WORD, NEXT],
    ),
    (
        "MUUO: it waits for the instructions before it, and goes to 1002",
        &[NOP, 0o040000_000000, NOP],
        &[AFTER_W + 3, AFTER_SERIAL],
    ),
    (
        // The interrupt waits for WRPI, reads its instruction, and does
        // it in place of the CAI at 1002.
        "WRPI starts an interrupt of level 7, with JSR 1002 at 5056",
        &[NOP, 0o700600_006201, NOP, NOP],
        &[NEXT, AFTER_SERIAL + 1 + PASS, AFTER_SERIAL],
    ),
    (
        "the low digits of a store are not an AC: MOVEM 1,2003 / MOVE 2,2000(3)",
        &[0o202040_002003, 0o200103_002000],
        &[NEXT],
    ),
    (
        "PUSHJ 17,1002 waits for its pointer, and the fetch does not",
        &[0o201740_002100, 0o260740_001002, NOP],
        &[TO_ADDRESS, NEXT],
    ),
    (
        "JSR 1002, which goes to the word after its store",
        &[NOP, 0o264000_001002, NOP, NOP],
        &[NEXT, WRONG, NEXT],
    ),
    (
        "a skip that does not skip: CAIE 1,777777, then CAI (it never skips)",
        &[0o302040_777777, NOP, 0o201040_000005],
        &[NEXT, NEXT],
    ),
    (
        "a skip that skips the first CAI, which only takes its clock: CAIE 1,0",
        &[0o302040_000000, NOP, NOP],
        &[NEXT + 1, NEXT],
    ),
    (
        "a load after a store of the same word: MOVEM 1,2005 / MOVE 2,2005",
        &[0o202040_002005, 0o200100_002005],
        &[LATE],
    ),
    (
        "the same with a CAI between them",
        &[0o202040_002005, NOP, 0o200100_002005],
        &[NEXT, NEXT],
    ),
    (
        "PUSH 17,2000 two times: the second one has the pointer of the first one from A",
        &[NOP, 0o261740_002000, 0o261740_002000],
        &[NEXT + 1, NEXT + 1],
    ),
    (
        "the count of AOJ 1, for MOVE 2,2000(1)",
        &[0o340040_000000, 0o200101_002000],
        &[NEXT],
    ),
    (
        "of AOBJN 1,0, with a CAI between them",
        &[0o253040_000000, NOP, 0o200101_002000],
        &[NEXT, NEXT],
    ),
    (
        "of SOJ 10, two times for MOVE 2,2000(10)",
        &[0o360400_000000, 0o360400_000000, 0o200110_002000],
        &[NEXT, NEXT],
    ),
    (
        "of POP 17,2003 for MOVE 2,(17)",
        &[NOP, 0o262740_002003, 0o200117_000000],
        &[NEXT + 1, NEXT],
    ),
    (
        "not of an AOJ 1, that CAIE 1,1 before it can skip",
        &[0o302040_000001, 0o340040_000000, 0o200101_002000],
        &[NEXT, TO_ADDRESS],
    ),
    (
        "a store with an index register: MOVEM 1,2003(3) / MOVE 2,2000(5)",
        &[0o202043_002003, 0o200105_002000],
        &[NEXT],
    ),
    (
        "the same to AC 5, so the MOVE starts again: MOVEM 1,5(3)",
        &[0o202043_000005, 0o200105_002000],
        &[AFTER_SERIAL],
    ),
    (
        "without an index register, D knows the AC and waits: MOVEM 1,5",
        &[0o202040_000005, 0o200105_002000],
        &[AFTER_W - 1],
    ),
    (
        "a flag, and an instruction that reads it: ADDI 1,1 / JFCL 17,",
        &[0o271040_000001, 0o255740_001000],
        &[NEXT],
    ),
    ("MOVE 1,@2000", &[NOP, 0o200060_002000], &[NEXT + WORD]),
    ("XCT 2001", &[NOP, 0o256000_002001], &[NEXT + WORD]),
    ("PUSH 17,2000", &[NOP, 0o261740_002000], &[NEXT + 1]),
    ("POP 17,2003", &[NOP, 0o262740_002003], &[NEXT + 1]),
    (
        "PUSHJ 17,1003",
        &[NOP, 0o260740_001002, NOP],
        &[NEXT, AFTER_D],
    ),
    (
        "PUSHJ 17,1002(1)",
        &[NOP, 0o260741_001002, NOP],
        &[NEXT + 1, WRONG],
    ),
    (
        "POPJ 17,",
        &[NOP, 0o263740_000000, NOP],
        &[NEXT, WRONG + LOOK],
    ),
    (
        "JRA 1,1002",
        &[NOP, 0o267040_001002, NOP],
        &[NEXT + PASS, WRONG],
    ),
    ("LDB 1,2002", &[NOP, 0o135040_002002], &[NEXT + WORD]),
    (
        "ILDB 1,2012, whose pointer goes to the next word",
        &[NOP, 0o134040_002012],
        &[NEXT + WORD],
    ),
    ("IDPB 1,2002", &[NOP, 0o136040_002002], &[NEXT + WORD]),
    ("IBP 2002", &[NOP, 0o133000_002002], &[NEXT]),
    (
        // The addresses, the AC, and a read and a write for each word.
        "BLT 1,3 with AC 1 = 0: 4 words",
        &[NOP, 0o251040_000003],
        &[NEXT + 2 * PASS + 2 * 4 - 1],
    ),
    (
        // One read, and then only the writes.
        "BLT 17,2107 from the word before: 8 words",
        &[0o505740_002077, 0o251740_002107],
        &[NEXT + 2 * PASS + 1 + 8 - 1],
    ),
    ("DMOVE 1,2000", &[NOP, 0o120040_002000], &[NEXT + 3]),
    ("DADD 1,2000", &[NOP, 0o114040_002000], &[NEXT + 3]),
    ("DMOVEM 1,2004", &[NOP, 0o124040_002004], &[NEXT + 1]),
    ("LSHC 1,7", &[NOP, 0o246040_000007], &[NEXT + 2]),
    // The unit starts after X. The product is there after 4 clocks, in
    // time for M of the pass of the result.
    ("IMULI 1,3", &[NOP, 0o221040_000003], &[NEXT + PASS + 2]),
    ("MULI 1,3", &[NOP, 0o225040_000003], &[NEXT + PASS + 3]),
    // 2 clocks more, then 18 steps for a dividend with a 1 in its first
    // 6 bits. Each 6 zeros before the first 1 take one clock, not 3. If
    // they are the last steps, D gets the end 2 clocks later.
    (
        "IDIVI 16,3",
        &[NOP, 0o231700_000003],
        &[NEXT + PASS + 2 + 18],
    ),
    (
        "IDIVI 17,3 with 11 bits in AC 17",
        &[NOP, 0o231740_000003],
        &[NEXT + PASS + 2 + 4 + 6],
    ),
    (
        "DIVI 1,3 of 0",
        &[NOP, 0o235040_000003],
        &[NEXT + 1 + PASS + 2 + 6 + 2],
    ),
    // The alignment and the sum come before D can go on.
    ("FADR 1,2006", &[NOP, 0o144040_002006], &[NEXT + PASS + 2]),
    ("FSC 17,3", &[NOP, 0o132740_000003], &[NEXT + PASS + 2]),
    ("FIX 1,2006", &[NOP, 0o122040_002006], &[NEXT + PASS + 2]),
    ("FMPR 1,2006", &[NOP, 0o164040_002006], &[NEXT + PASS + 3]),
    // The magnitudes, the compare, 14 steps, the sign, the sum.
    (
        "FDVR 17,2006",
        &[NOP, 0o174740_002006],
        &[NEXT + PASS + 2 + 14 + 2],
    ),
    (
        "FDVR 17,2003: no result",
        &[NOP, 0o174740_002003],
        &[NEXT + PASS + 3],
    ),
    (
        "DFAD 1,2006",
        &[NOP, 0o110040_002006],
        &[NEXT + 1 + PASS + 2 + 1],
    ),
    (
        "DFMP 1,2006",
        &[NOP, 0o112040_002006],
        &[NEXT + 1 + PASS + 3 + 1],
    ),
    (
        "DFDV 16,2006",
        &[NOP, 0o113700_002006],
        &[NEXT + 1 + PASS + 2 + 32 + 2 + 1],
    ),
    (
        "IDIVI 1,0: no result",
        &[NOP, 0o231040_000000],
        &[NEXT + PASS + 2],
    ),
    ("ASHC 1,7", &[NOP, 0o244040_000007], &[NEXT + 1 + PASS + 7]),
    ("XCTR 4,2001", &[NOP, 0o103200_002001], &[NEXT + PASS]),
    (
        "UMOVEM and UMOVE do not wait: MOVEI 1,5 / UMOVEM 1,2003 / UMOVE 2,2004",
        &[0o201040_000005, 0o705040_002003, 0o704100_002004],
        &[NEXT, NEXT],
    ),
];

/// With the page table. Each program starts with an empty table.
const PAGED: &[Program] = &[
    (
        "MOVE 1,2003 with a refill, and MOVE 1,3000 in the same ITS page",
        &[NOP, NOP, 0o200040_002003, 0o200040_003000],
        &[NEXT, NEXT + TO_REFILL + REFILL, NEXT],
    ),
    (
        "ADD 16,16 has an overflow, and the trap does the CAI at 5421",
        &[0o270700_000016, NOP, NOP],
        // As an interrupt: D finds the event in one clock.
        &[AFTER_SERIAL + 1 + PASS, AFTER_SERIAL],
    ),
];

#[derive(Clone, Copy)]
/// A program that runs two times. In the second run, the table of targets knows
/// the jumps and skips of the first one.
struct Learned {
    name: &'static str,
    /// The program of the first run, if it is another one.
    before: &'static [u64],
    program: &'static [u64],
    /// The words that the core does in the second run, and their clocks. No
    /// clocks: the test is only for the words.
    trace: &'static [u64],
    clocks: &'static [u64],
    paging: bool,
}
const SOJG: u64 = 0o367400_001000;
const LOOP: [u64; 21] = {
    let mut words = [SOJG; 21];
    words[20] = NOP;
    words
};
const LOOP_CLOCKS: [u64; 20] = {
    let mut clocks = [NEXT; 20];
    clocks[19] = WRONG;
    clocks
};
const JRST: u64 = 0o254000_001003;
const CAIE: u64 = 0o302400_000024;
const PUSHJ: u64 = 0o260740_001003;
const AOS: u64 = 0o350017_000000;
const POPJ: u64 = 0o263740_000000;
const TO_17: u64 = 0o202040_000017;
const LEARNED: &[Learned] = &[
    Learned {
        name: "a jump to Y: JRST 1001",
        before: &[],
        program: &[0o254000_001001, NOP],
        trace: &[0o254000_001001, NOP],
        clocks: &[NEXT],
        paging: false,
    },
    Learned {
        name: "a jump with an index register: JRST 1002(1)",
        before: &[],
        program: &[0o254001_001002, 0, NOP],
        trace: &[0o254001_001002, NOP],
        clocks: &[NEXT],
        paging: false,
    },
    Learned {
        name: "a skip that skips a jump: CAIE 1,0 / JRST 1000",
        before: &[],
        program: &[0o302040_000000, 0o254000_001000, NOP],
        trace: &[0o302040_000000, NOP],
        clocks: &[NEXT],
        paging: false,
    },
    Learned {
        name: "JSR 1002",
        before: &[],
        program: &[NOP, 0o264000_001002, 0, NOP],
        trace: &[NOP, 0o264000_001002, NOP],
        clocks: &[NEXT, NEXT],
        paging: false,
    },
    Learned {
        name: "a loop: SOJG 10,1000, 19 times to itself, then CAI",
        before: &[],
        program: &[SOJG, NOP],
        trace: &LOOP,
        clocks: &LOOP_CLOCKS,
        paging: false,
    },
    Learned {
        // D knows the return address, but not the page.
        name: "PUSHJ 17,1003, 4 times CAI, and POPJ 17,",
        before: &[],
        program: &[PUSHJ, NOP, 0, NOP, NOP, NOP, NOP, POPJ],
        trace: &[PUSHJ, NOP, NOP, NOP, NOP, POPJ, NOP],
        clocks: &[NEXT, NEXT, NEXT, NEXT, NEXT, AFTER_D + LOOK],
        paging: false,
    },
    Learned {
        name: "the same with AOS (17), which returns to the word after the next one",
        before: &[],
        program: &[
            PUSHJ, 0, NOP, NOP, NOP, NOP, NOP, AOS, NOP, NOP, NOP, NOP, POPJ,
        ],
        trace: &[
            PUSHJ, NOP, NOP, NOP, NOP, AOS, NOP, NOP, NOP, NOP, POPJ, NOP,
        ],
        clocks: &[
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            AFTER_D + LOOK,
        ],
        paging: false,
    },
    Learned {
        // The fetch is at 1001, from the old pointer. When D knows the new one,
        // the stack has the right address for it, but the fetch is not there.
        name: "PUSHJ 17,1003, AOS 2105, MOVEM 1,17 with 2105 in AC 1, POPJ 17,",
        before: &[],
        program: &[
            PUSHJ,
            0,
            NOP,
            0o350000_002105,
            0o201040_002105,
            NOP,
            NOP,
            NOP,
            NOP,
            TO_17,
            POPJ,
        ],
        trace: &[
            PUSHJ,
            0o350000_002105,
            0o201040_002105,
            NOP,
            NOP,
            NOP,
            NOP,
            TO_17,
            POPJ,
            NOP,
        ],
        clocks: &[],
        paging: false,
    },
    Learned {
        // Each word of the DMOVE has its own pass. AC 3 gets 1002 from 2011.
        name: "AOJ 1, / DMOVE 2,2007(1) / JRST 2(3)",
        before: &[],
        program: &[0o340040_000000, 0o120101_002007, 0o254003_000002, 0, NOP],
        trace: &[0o340040_000000, 0o120101_002007, 0o254003_000002, NOP],
        clocks: &[],
        paging: false,
    },
    Learned {
        // The old stack pointer gives 1002.
        name: "JRST 1003, and there: MOVEI 2,2105 / MOVEM 2,17(3) / POP 17,1 / JRST (1)",
        before: &[],
        program: &[
            JRST,
            NOP,
            0,
            0o201100_002105,
            0o202103_000017,
            0o262740_000001,
            0o254001_000000,
        ],
        trace: &[
            JRST,
            0o201100_002105,
            0o202103_000017,
            0o262740_000001,
            0o254001_000000,
            NOP,
        ],
        clocks: &[],
        paging: false,
    },
    Learned {
        // The jump and the count need the AC that the store changes.
        name: "MOVEI 2,2 / MOVEM 2,5(3) / JRST 1002(5) / the same with AC 6 and an AOJ 6, before the JRST",
        before: &[],
        program: &[
            0o201100_000002,
            0o202103_000005,
            0o254005_001002,
            0,
            0o202103_000006,
            0o340300_000000,
            0o254006_001004,
            NOP,
        ],
        trace: &[
            0o201100_000002,
            0o202103_000005,
            0o254005_001002,
            0o202103_000006,
            0o340300_000000,
            0o254006_001004,
            NOP,
        ],
        clocks: &[],
        paging: false,
    },
    Learned {
        // If the CAIE skips, the fetch after the AOJA is wrong too.
        name: "CAIE 1,1 / AOJA 1,1003 / MOVE 2,2000(1) there",
        before: &[],
        program: &[0o302040_000001, 0o344040_001003, 0, 0o200101_002000],
        trace: &[0o302040_000001, 0o344040_001003, 0o200101_002000],
        clocks: &[NEXT, NEXT],
        paging: false,
    },
    Learned {
        name: "JRST 1012 in place of a CAI, then POPJ 17, there",
        before: &[
            PUSHJ,
            NOP,
            0,
            NOP,
            NOP,
            NOP,
            NOP,
            NOP,
            0o254000_001012,
            0,
            NOP,
        ],
        program: &[PUSHJ, NOP, 0, NOP, NOP, NOP, NOP, NOP, POPJ, 0, 0],
        trace: &[PUSHJ, NOP, NOP, NOP, NOP, NOP, POPJ, NOP],
        clocks: &[NEXT, NEXT, NEXT, NEXT, NEXT, NEXT, WRONG + LOOK],
        paging: false,
    },
    Learned {
        name: "POPJ 17, without a PUSHJ before it",
        before: &[],
        program: &[POPJ, 0, NOP],
        trace: &[POPJ, NOP],
        clocks: &[WRONG + LOOK],
        paging: false,
    },
    Learned {
        name: "the word is not a jump any more: JRST 1002, then CAI",
        before: &[0o254000_001002, 0, NOP],
        program: &[NOP, 0o201040_000005, 0],
        trace: &[NOP, 0o201040_000005],
        clocks: &[WRONG],
        paging: false,
    },
    Learned {
        // The guess is the address of the word with the PC, not that PC.
        name: "JRST 1010, then POPJ 17, with 1010 in AC 17",
        before: &[NOP, 0o254000_001010, 0, 0, 0, 0, 0, 0, NOP],
        program: &[0o201740_001010, 0o263740_000000, 0, NOP, 0, 0, 0, 0, 0o1003],
        trace: &[0o201740_001010, 0o263740_000000, NOP],
        clocks: &[TO_ADDRESS, WRONG + LOOK],
        paging: false,
    },
    Learned {
        // The first one waits in M for the page of its store, and the second one
        // is after it.
        name: "PUSHJ 17,1003(1) with a refill, then PUSHJ 2,1006",
        before: &[],
        program: &[0o260741_001003, 0, 0, 0o260100_001006, 0, 0, NOP],
        trace: &[0o260741_001003, 0o260100_001006, NOP],
        clocks: &[],
        paging: true,
    },
    Learned {
        // AC 10 is 24 only in the first pass of the loop.
        name: "a skip that skips one time: CAIE 10,24, 8 times CAI, SOJG 10,1000",
        before: &[],
        program: &[CAIE, NOP, NOP, NOP, NOP, NOP, NOP, NOP, NOP, SOJG],
        trace: &[
            CAIE, NOP, NOP, NOP, NOP, NOP, NOP, NOP, SOJG, // it skips
            CAIE, NOP, NOP, NOP, NOP, NOP, NOP, NOP, NOP, SOJG, // it does not
            CAIE, NOP,
        ],
        clocks: &[
            NEXT + 1,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT, //
            WRONG,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT,
            NEXT, //
            NEXT,
        ],
        paging: false,
    },
    Learned {
        // The record of the trap has the word that it replaces.
        name: "an overflow trap in place of a jump that the table knows",
        before: &[],
        program: &[0o270700_000016, JRST, 0, NOP],
        trace: &[0o270700_000016, JRST, JRST, NOP],
        clocks: &[AFTER_SERIAL + 1 + PASS, AFTER_SERIAL, NEXT],
        paging: true,
    },
];

/// A program that brings the lines of the test into the cache.
const LOADER: u32 = 0o3100;

/// Jumps at the same places of the table, with another address: after them, the
/// table does not know the program.
const FORGET: u32 = 0o21000;
const JUMPS: u32 = 48;

/// The addresses that [`LOADER`] reads.
fn lines() -> Vec<u64> {
    let data = DATA.iter().map(|d| u64::from(d.0));
    let program = (0o1000..0o1030).step_by(8);
    let more = (0o2010..0o2120).step_by(8).chain([0o3000]);
    data.chain(program).chain(more).collect()
}

pub fn all(b: &mut Bench) -> Result<(), String> {
    let mut out = Run::default();
    let lines = lines();
    for (k, a) in lines.iter().enumerate() {
        b.memory(LOADER + k as u32, W36::wrap(0o200 << 27 | a))?;
    }
    for a in FORGET..FORGET + JUMPS {
        b.memory(a, W36::wrap(0o254000 << 18 | u64::from(a + 1)))?;
    }
    let first_runs = PROGRAMS.iter().map(|p| (p, false));
    let first_runs = first_runs.chain(PAGED.iter().map(|p| (p, true)));
    let first_runs = first_runs.map(|(&(name, program, clocks), paging)| {
        let l = Learned {
            name,
            before: &[],
            program,
            trace: program,
            clocks,
            paging,
        };
        (l, 1)
    });
    for (l, runs) in first_runs.chain(LEARNED.iter().map(|&l| (l, 2))) {
        for (a, w) in DATA {
            b.memory(a, W36::wrap(w))?;
        }
        let mut state = State::of(&Machine::new());
        state.acs[0][8] = W36::wrap(20);
        state.acs[0][14] = W36::wrap(0o200000_000000);
        state.acs[0][15] = W36::wrap(0o2100);
        state.pc = Half::wrap(0o1000);
        state.sys[..2].fill(W36::wrap(0o5000));
        if l.paging {
            state.sys[1] = W36::wrap(1 << 22 | 0o5000);
            state.sys[5] = W36::wrap(0o7000);
        }
        let mut first = State::of(&Machine::new());
        first.pc = Half::wrap(u64::from(FORGET));
        b.load(&first)?;
        b.go(u64::from(JUMPS), (0, 0), 10_000, &mut out)?;
        first.pc = Half::wrap(u64::from(LOADER));
        for run in 0..runs {
            // The words after the program do not change its clocks.
            let other = run + 1 < runs && !l.before.is_empty();
            let program = if other { l.before } else { l.program };
            let words = program.iter().copied().chain([NOP; 40]);
            for (a, w) in (0o1000..).zip(words) {
                b.memory(a, W36::wrap(w))?;
            }
            b.load(&first)?;
            b.go(lines.len() as u64, (0, 0), 10_000, &mut out)?;
            b.sweep()?;
            b.load(&state)?;
            // Near the limit, the core does one instruction at a time.
            b.go(l.trace.len() as u64 + 16, (0, 0), 1000, &mut out)?;
        }
        let (name, want) = (l.name, l.clocks);
        let list = || out.records.iter().take(l.trace.len());
        if !list().map(|r| r.word.get()).eq(l.trace.iter().copied()) {
            let words: Vec<_> = list().map(|r| r.word.halves_text()).collect();
            return Err(format!("\"{name}\": the core does {words:?}"));
        }
        let at: Vec<u64> = list().map(|r| r.clock).collect();
        let got: Vec<u64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        if !want.is_empty() && got != want {
            return Err(format!("clocks of \"{name}\": {got:?}, expected {want:?}"));
        }
    }
    give_up(b)
}

/// WRPI 200000 gives up. After the PS did it, the core does not stop again.
fn give_up(b: &mut Bench) -> Result<(), String> {
    b.memory(0o1000, W36::wrap(0o700600_200000))?;
    b.memory(0o1001, W36::wrap(NOP))?;
    let mut state = State::of(&Machine::new());
    for (pc, cause) in [(0o1000, Cause::Instruction), (0o1001, Cause::Limit)] {
        state.pc = Half::wrap(pc);
        b.load(&state)?;
        if b.go(1, (0, 0), 1000, &mut Run::default())? != cause {
            return Err(format!("the stop at {pc:o}, expected {cause:?}"));
        }
    }
    Ok(())
}
