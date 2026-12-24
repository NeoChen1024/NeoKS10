// The types of the pipelined core (docs/core.md).
package pdp10_pkg;
  typedef logic [35:0] word_t;
  typedef logic [17:0] half_t;

  // The program flags: the left half of a PC word, bits 0 to 12. The index
  // is the bit of the half word, so DEC bit n is index 17 - n.
  typedef logic [17:5] flags_t;
  localparam int FL_AROV = 17;
  localparam int FL_CRY0 = 16;
  localparam int FL_CRY1 = 15;
  localparam int FL_FOV = 14;
  localparam int FL_FPD = 13;
  localparam int FL_TRAP2 = 8;
  localparam int FL_TRAP1 = 7;

  typedef enum logic [3:0] {
    FN_MOVE,   // sub: the operand, swapped, negated, its magnitude
    FN_ADD,    // or subtract
    FN_LOGIC,  // sub: the truth table of the Boolean functions
    FN_HALF,   // sub: to the right half, the other half (2 bits), swap
    FN_TEST,   // sub: the change of the AC (2 bits), swapped mask
    FN_SHIFT,  // sub: ASH, ROT, LSH
    FN_AOB,    // 1 to each half
    FN_JFFO,
    FN_JFCL,
    FN_PC,     // the PC word
    FN_JSA     // E,,PC+1
  } fn_e;

  // What the decoder gives.
  typedef struct packed {
    logic       known;     // the logic has this instruction
    fn_e        fn;
    logic [3:0] sub;
    logic       rd_e;      // the operand is C(E), else 0,,E
    logic       wr_e;
    logic       rd_ac;
    logic       wr_ac;
    logic       next_ac;   // the result goes to AC+1
    logic       src_ac;    // the only operand is the AC
    logic       ac_to_e;   // E gets the AC, not the result
    logic       one;       // the second operand is 1
    logic       minus;     // the adder subtracts
    logic       negate;    // the adder gives 0 minus the operand
    logic       skip;      // the condition skips
    logic       cond;      // the condition jumps
    logic       jump;      // always jumps
    logic       past_e;    // the jump goes to E+1
    logic       serial;    // it uses the flags: it waits for an empty pipeline
    logic [2:0] when_;     // the condition: the low bits of the opcode
  } ctl_t;

  // The record of a completed instruction, for the comparison with
  // ks10-core-soft (docs/core.md, "The comparison").
  typedef struct packed {
    half_t      pc;
    word_t      word;
    half_t      next;
    flags_t     flags;
    logic       mem;       // a write of main memory at E
    logic       e_ac;      // a write of the AC at E
    half_t      e;
    word_t      e_val;
    logic       ac;        // a write of an AC, after the one at E
    logic [3:0] ac_n;
    word_t      ac_val;
  } record_t;
endpackage
