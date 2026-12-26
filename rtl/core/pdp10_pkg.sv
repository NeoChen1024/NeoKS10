// The types of the pipelined core (docs/core.md).
package pdp10_pkg;
  typedef logic [35:0] word_t;
  typedef logic [17:0] half_t;
  typedef logic [19:0] phys_t;  // a physical address

  // The program flags: the left half of a PC word, bits 0 to 12. The index
  // is the bit of the half word, so DEC bit n is index 17 - n.
  typedef logic [17:5] flags_t;
  localparam int FL_AROV = 17;
  localparam int FL_CRY0 = 16;
  localparam int FL_CRY1 = 15;
  localparam int FL_FOV = 14;
  localparam int FL_FPD = 13;
  localparam int FL_USER = 12;
  localparam int FL_USERIO = 11;  // in executive mode: the mode before was user
  localparam int FL_ONEPROC = 9;  // only in a word: the core has no such flag
  localparam int FL_TRAP2 = 8;
  localparam int FL_TRAP1 = 7;
  localparam int FL_FXU = 6;
  localparam int FL_NODIV = 5;
  localparam flags_t TRAPS = 13'd1 << (FL_TRAP2 - 5) | 13'd1 << (FL_TRAP1 - 5);

  typedef enum logic [3:0] {
    FN_MOVE,   // sub: the operand, swapped, negated, its magnitude
    FN_ADD,    // or subtract, or negate
    FN_LOGIC,  // sub: the truth table of the Boolean functions
    FN_HALF,   // sub: to the right half, the other half (2 bits), swap
    FN_TEST,   // sub: the change of the AC (2 bits), swapped mask
    FN_SHIFT,  // sub: SH_*
    FN_AOB,    // the same number to each half; sub: AOB_*
    FN_JFFO,
    FN_JFCL,
    FN_PC,     // the PC word
    FN_JSA,    // E,,PC+1
    FN_IBP,    // the byte pointer; sub[0]: increment it
    FN_FLAGS,  // new flags; sub: LF_*
    FN_CONS    // skip if a word of the state and E have no common bit; sub[0]: if they have one
  } fn_e;

  // The functions of the rotator: the result is the rotated operand in one
  // mask, and another word in a second mask.
  localparam logic [3:0] SH_ASH = 4'd0;
  localparam logic [3:0] SH_ROT = 4'd1;
  localparam logic [3:0] SH_LSH = 4'd2;
  localparam logic [3:0] SH_ROTC = 4'd3;     // with the word of the pass before
  localparam logic [3:0] SH_LSHC_HI = 4'd4;  // the same
  localparam logic [3:0] SH_LSHC_LO = 4'd5;  // the same
  localparam logic [3:0] SH_LDB = 4'd6;
  localparam logic [3:0] SH_DPB = 4'd7;

  localparam logic [3:0] AOB_ONE = 4'd0;
  localparam logic [3:0] AOB_PUSH = 4'd1;  // 1, with the trap of a stack
  localparam logic [3:0] AOB_POP = 4'd2;   // -1, the same
  localparam logic [3:0] AOB_E = 4'd3;     // E, the same

  // The new flags: from the AC, from the operand, or from the result of the
  // pass before; or for the start of an executive program, from the operand.
  localparam logic [3:0] LF_A = 4'd0;
  localparam logic [3:0] LF_B = 4'd1;
  localparam logic [3:0] LF_T = 4'd2;
  localparam logic [3:0] LF_EXEC = 4'd5;

  // The address of a pass.
  typedef enum logic [3:0] {
    AD_E,
    AD_E1,   // E+1
    AD_E2,   // E+2
    AD_SP,   // the right half of the AC
    AD_SP1,  // the same, plus 1
    AD_SRC,  // the source of a block
    AD_DST,  // its destination
    AD_40,   // the words of an LUUO
    AD_41
  } addr_e;

  // The second operand, if it is not C(E) or 0,,E.
  typedef enum logic [2:0] {
    B_E,
    B_KEEP,  // that of the pass before
    B_T,     // the result of the last pass with `to_t`
    B_HI,    // the high or only word of a unit
    B_LO,    // its low word
    B_BLT    // the last value of the AC of a BLT
  } b_e;

  // The value of E, if it is not the result.
  typedef enum logic [2:0] {
    V_RES,
    V_AC,
    V_B,
    V_PC,   // the PC word
    V_PTR,  // the byte pointer
    V_UUO,  // the operation, the AC field and E of an UUO
    V_PCU,  // the PC word without the trap flags
    V_FLAGS // the flags,,0
  } v_e;

  // D waits until the pass has left X, and takes something from it.
  typedef enum logic [2:0] {
    LD_NONE,
    LD_EA,    // I, X and Y of an indirect word
    LD_XCT,   // an instruction
    LD_PTR,   // a byte pointer
    LD_BLOCK, // the addresses of a block
    LD_WAIT,  // nothing
    LD_LONG   // a unit has all operands: D waits for its result
  } ld_e;

  typedef enum logic [2:0] {
    FL_ADD,
    FL_SUB,
    FL_MUL,
    FL_DIV,
    FL_SCALE,  // FSC
    FL_FLOAT,  // FLTR
    FL_FIX,
    FL_FIXR
  } float_e;

  typedef enum logic [2:0] {
    LG_IMUL,
    LG_MUL,
    LG_IDIV,
    LG_DIV,
    LG_ASHC,
    LG_CIRC
  } long_e;

  // The words of the executive state, and the functions that change them. If
  // a pass has one and does not read E, its operand is the word.
  typedef enum logic [3:0] {
    SYS_NONE,
    SYS_APR,
    SYS_PI,
    SYS_UBR,
    SYS_EBR,
    SYS_DBR,       // by the AC field
    SYS_DBR1,
    SYS_DBR2,
    SYS_PCST,
    SYS_QUANTUM,
    SYS_LPMR,
    SYS_CLRPT,     // one entry of the page table
    SYS_DISMISS,   // the end of an interrupt
    SYS_INTERRUPT  // its start
  } sys_e;

  // The state that the PS reads and writes: `st_a` is 0 to 177 for the 8 AC
  // blocks, else 200 plus one of these.
  localparam logic [3:0] ST_PC = 4'd0;
  localparam logic [3:0] ST_FLAGS = 4'd1;
  localparam logic [3:0] ST_UBR = 4'd2;
  localparam logic [3:0] ST_EBR = 4'd3;
  localparam logic [3:0] ST_DBR1 = 4'd4;
  localparam logic [3:0] ST_DBR2 = 4'd5;
  localparam logic [3:0] ST_DBR3 = 4'd6;
  localparam logic [3:0] ST_DBR4 = 4'd7;
  localparam logic [3:0] ST_APR = 4'd8;    // as RDAPR
  localparam logic [3:0] ST_PI = 4'd9;     // as RDPI
  localparam logic [3:0] ST_PCST = 4'd10;
  localparam logic [3:0] ST_QUANTUM = 4'd11;
  localparam logic [3:0] ST_BUS = 4'd12;   // the requests of the devices
  localparam logic [3:0] ST_SWEEP = 4'd13; // a write clears the page table

  // What the decoder gives for one pass.
  typedef struct packed {
    logic       known;     // the logic has this instruction
    logic       last;      // the pass completes the instruction
    fn_e        fn;
    logic [3:0] sub;
    addr_e      adr;
    b_e         b;
    v_e         v;
    ld_e        ld;
    logic       rd_e;      // the operand is C(E), else 0,,E
    logic       wr_e;
    logic       may_wr;    // a later pass writes E: a page without this access fails now
    logic       rd_ac;
    logic       wr_ac;
    logic       rd_next;   // the AC that it reads is AC+1
    logic       rd_x;      // the AC that it reads is the index register
    logic       next_ac;   // the result goes to AC+1
    logic       both;      // a later pass reads AC and AC+1
    logic       free;      // the first pass did the wait; the AC is the old one
    logic       src_ac;    // the only operand is the AC
    logic       one;       // the second operand is 1
    logic       minus;     // the adder subtracts
    logic       negate;    // the adder gives 0 minus the operand
    logic       chain;     // the carry comes from the pass before
    logic       quiet;     // no flags
    logic       count;     // the right half of the result is that of the AC plus 1
    logic       down;      // or minus 1
    logic       to_t;
    logic       sign_0;    // bit 0 of the result is 0
    logic       sign_hi;   // bit 0 of the result is that of the pass before
    logic       skip;      // the condition skips
    logic       cond;      // the condition jumps
    logic       jump;      // always jumps
    logic       direct;    // to Y of the word: D changes the fetch
    logic       past_e;    // the jump goes to E+1
    logic       to_b;      // the jump goes to the operand
    logic       hold_e;    // keep E for `to_held`
    logic       to_held;
    logic       call;      // clear the flags as a subroutine call
    logic       fpd_set;
    logic       fpd_clr;
    logic       first;     // the first operands of a unit
    logic       fp;        // of the floating point unit; sub: float_e, rounding
    logic       result;    // the flags of the unit
    logic       phys;      // the memory address is one of a process table
    sys_e       sys;
    logic       sys_wr;    // W changes the state `sys`
    logic       serial;    // the next instruction starts again after W
    logic       alone;     // D waits until all instructions before it are done
    logic       clr_all;   // the flags are 0 after it
    logic       block;     // a word of a BLT
    logic       second;    // the reference is one of the second kind of XCTR: byte data, the source of a BLT
    logic       xctr;      // the AC field has the bits of XCTR
    logic       umove;     // the reference is in the previous context
    logic       quit;      // the instruction gives up
    logic       io;        // an I/O instruction: X waits for the PS
    logic       io_byte;
    logic [2:0] when_;     // the condition: the low bits of the opcode
  } ctl_t;

  // The record of a completed pass, for the comparison with ks10-core-soft
  // (docs/core.md, "The comparison").
  typedef struct packed {
    logic       last;      // the instruction is complete
    logic       ev;        // an interrupt or a trap, in place of the instruction
    half_t      pc;
    word_t      word;
    half_t      next;
    flags_t     flags;
    logic       mem;       // a write of main memory at E
    logic       e_ac;      // a write of the AC at E
    logic       prev;      // this AC is one of the previous block
    phys_t      e;         // the physical address
    word_t      e_val;
    logic       ac;        // a write of an AC, after the one at E
    logic [3:0] ac_n;
    word_t      ac_val;
  } record_t;

  // What the front panel shows of the core, with the flags and the PC
  // (docs/front-panel.md).
  typedef struct packed {
    word_t      word;          // the instruction in progress, or the last one
    half_t      e;             // its address, or that of an indirect word
    word_t      data;          // the last word that an instruction read or wrote at its address
    logic [7:0] apr_flags;
    logic [6:0] pi_requested;
    logic [6:0] pi_progress;
    logic       pi_on;
    logic [6:0] pi_active;
    logic [6:0] bus;           // the requests of the devices
    logic [2:0] block;
    logic       paging;
  } view_t;
endpackage
