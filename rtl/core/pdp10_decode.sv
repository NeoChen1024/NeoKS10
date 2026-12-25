// The decoder of the pipelined core. The use of E comes from the dispatch
// ROM of spec/instructions.toml (rtl/gen/pdp10_ops_pkg.sv); the rest comes
// from the regular form of the opcodes (PRM 1982, chapter 2).
//
// An instruction with more than one address or result has passes: `step` is
// the number of the pass (docs/core.md, "The passes").
module pdp10_decode
  import pdp10_pkg::*;
  import pdp10_ops_pkg::*;
(
    input  logic [8:0] op,
    input  logic [3:0] ac,
    input  logic [1:0] step,
    input  logic       indexed,  // the word has an index register
    input  logic       indirect,  // the word has the indirect bit
    input  logic       kept,      // the operand is still the last word of the address
    input  logic       user,
    input  logic       io_legal,
    output ctl_t       c
);
  logic [1:0] mode;  // basic, immediate, memory, both or self
  assign mode = op[1:0];

  // The words of 700 to 702 by the AC field: a read to E.
  function automatic sys_e reads(input logic [8:0] code, input logic [3:0] n);
    unique casez ({code[1:0], n})
      {2'd0, 4'o15}: return SYS_PI;
      {2'd1, 4'o01}: return SYS_UBR;
      {2'd1, 4'o05}: return SYS_EBR;
      {2'd1, 4'o11}: return SYS_PCST;
      {2'd2, 4'b00??}: return SYS_DBR;
      default: return SYS_NONE;
    endcase
  endfunction
  // A write with E, or with C(E).
  function automatic sys_e writes(input logic [8:0] code, input logic [3:0] n);
    unique casez ({code[1:0], n})
      {2'd0, 4'o04}: return SYS_APR;
      {2'd0, 4'o14}: return SYS_PI;
      {2'd1, 4'o02}: return SYS_CLRPT;
      {2'd1, 4'o03}: return SYS_UBR;
      {2'd1, 4'o04}: return SYS_EBR;
      {2'd1, 4'o13}: return SYS_PCST;
      {2'd2, 4'b10??}: return SYS_DBR;
      default: return SYS_NONE;
    endcase
  endfunction

  always_comb begin
    c = '0;
    c.known = 1'b1;
    c.last = 1'b1;
    c.fn = FN_MOVE;
    c.rd_e = OP_READS_E[op];
    c.wr_e = OP_WRITES_E[op];
    c.when_ = op[2:0];
    unique casez (op)
      9'o20?, 9'o21?: begin  // MOVE, MOVS, MOVN, MOVM
        c.sub = {2'b0, op[3:2]};
        c.negate = op[3];
        c.minus = op[3];
        c.src_ac = mode == 2'd2;
        c.rd_ac = mode == 2'd2;
        c.wr_ac = !mode[1] || mode[0] && ac != 0;
      end
      9'o105: begin  // ADJSP
        c.fn = FN_AOB;
        c.sub = AOB_E;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
      end
      9'o110, 9'o111, 9'o112, 9'o113: begin  // DFAD, DFSB, DFMP, DFDV
        // The high words, the low words, then the two results.
        c.last = step == 2'd3;
        c.rd_e = !step[1];
        if (!step[1]) begin
          c.adr = step[0] ? AD_E1 : AD_E;
          c.rd_ac = 1'b1;
          c.rd_next = step[0];
          c.first = !step[0];
          c.fp = 1'b1;
          c.sub = {1'b1, 1'b0, op[1:0]};
          c.ld = step[0] ? LD_LONG : LD_NONE;
        end else begin
          c.b = step[0] ? B_LO : B_HI;
          c.result = !step[0];
          c.wr_ac = 1'b1;
          c.next_ac = step[0];
        end
      end
      9'o122, 9'o126, 9'o127, 9'o132: begin  // FIX, FIXR, FLTR, FSC
        c.last = step[0];
        if (!step[0]) begin
          c.rd_e = !op[3];
          c.rd_ac = op[3];
          c.first = 1'b1;
          c.fp = 1'b1;
          c.sub = op[3] ? {1'b0, FL_SCALE} : op[0] ? {1'b1, FL_FLOAT} : op[2] ? {1'b0, FL_FIXR} : {1'b0, FL_FIX};
          c.ld = LD_LONG;
        end else begin
          c.rd_e = 1'b0;
          c.b = B_HI;
          c.result = 1'b1;
          c.wr_ac = 1'b1;
        end
      end
      9'o14?, 9'o15?, 9'o16?, 9'o17?: begin  // FAD, FSB, FMP, FDV
        c.known = op[2:0] != 3'd1;  // not the long forms of the KA10
        c.last = step[0];
        c.wr_e = 1'b0;
        if (!step[0]) begin
          c.may_wr = mode[1];
          c.rd_ac = 1'b1;
          c.first = 1'b1;
          c.fp = 1'b1;
          c.sub = {op[2], 1'b0, op[4:3]};
          c.ld = LD_LONG;
        end else begin
          c.rd_e = 1'b0;
          c.b = B_HI;
          c.result = 1'b1;
          c.wr_e = mode[1];
          c.wr_ac = mode != 2'd2;
        end
      end
      9'o114, 9'o115, 9'o120, 9'o121: begin  // DADD, DSUB, DMOVE, DMOVN
        // Both words of E, the low result, then the high result to AC and
        // the low result to AC+1: no write before the last read.
        c.last = step == 2'd3;
        c.rd_e = !step[1];
        c.adr = step[0] ? AD_E1 : AD_E;
        c.to_t = !step[1];
        c.b = step[1] ? B_T : B_E;
        c.both = !op[4] && step == 2'd0;
        c.free = step != 2'd0;
        c.wr_ac = step[1];
        c.next_ac = step == 2'd3;
        if ((!op[4] || op[0]) && (step[1] ^ step[0])) begin
          c.fn = FN_ADD;
          c.minus = op[0];
          c.negate = op[4];
          c.chain = step[1];
          c.quiet = !step[1];
          c.rd_ac = !op[4];
          c.rd_next = !step[1];
        end
        c.sign_0 = op[4] && op[0] && step == 2'd3;
        c.sign_hi = !op[4] && step == 2'd3;
      end
      9'o124, 9'o125: begin  // DMOVEM, DMOVNM: E+1 first
        c.last = step[0];
        c.adr = step[0] ? AD_E : AD_E1;
        c.src_ac = 1'b1;
        c.rd_ac = 1'b1;
        c.rd_next = !step[0];
        c.both = !step[0];
        c.free = step[0];
        c.rd_e = 1'b0;
        c.wr_e = 1'b1;
        if (op[0]) begin
          c.fn = FN_ADD;
          c.minus = 1'b1;
          c.negate = 1'b1;
          c.chain = step[0];
          c.quiet = !step[0];
          c.sign_0 = !step[0];
        end
      end
      9'o133, 9'o134, 9'o135, 9'o136, 9'o137: begin
        // IBP, ILDB, LDB, IDPB, DPB. ADJBP (IBP with an AC) is not here.
        c.known = op[2] || ac == 0;
        c.rd_e = 1'b1;
        if (step == 2'd0) begin
          c.fn = FN_IBP;
          c.sub[0] = !op[2] || !op[0];
          c.wr_e = c.sub[0];
          c.v = V_PTR;
          c.last = !op[2];
          c.fpd_set = op[2];
          c.ld = op[2] ? LD_PTR : LD_NONE;
        end else begin
          c.second = 1'b1;
          c.fn = FN_SHIFT;
          c.sub = op[1] ? SH_DPB : SH_LDB;
          c.src_ac = op[1];
          c.rd_ac = op[1];
          c.wr_e = op[1];
          c.wr_ac = !op[1];
          c.fpd_clr = 1'b1;
        end
      end
      9'o22?, 9'o23?: begin  // IMUL, MUL, IDIV, DIV
        // The operands to the unit (DIV: AC+1 in a second pass), the high
        // or only result by the mode, then the low result to AC+1.
        c.wr_e = 1'b0;
        c.last = 1'b0;
        if (step == 2'd0) begin
          c.may_wr = mode[1];
          c.rd_ac = 1'b1;
          c.first = 1'b1;
          c.sub = {2'b0, op[3:2]};
          c.ld = op[3:2] == 2'b11 ? LD_NONE : LD_LONG;
        end else begin
          c.rd_e = 1'b0;
          if (op[3:2] == 2'b11 && step == 2'd1) begin
            c.rd_ac = 1'b1;
            c.rd_next = 1'b1;
            c.sub = {1'b0, LG_DIV};
            c.ld = LD_LONG;
          end else if (step[0] == (op[3:2] == 2'b11)) begin
            c.b = B_LO;
            c.wr_ac = 1'b1;
            c.next_ac = 1'b1;
            c.last = 1'b1;
          end else begin
            c.b = B_HI;
            c.result = 1'b1;
            c.wr_e = mode[1];
            c.wr_ac = mode != 2'd2;
            c.last = mode == 2'd2 || op[3:2] == 2'b00;
          end
        end
      end
      9'o244, 9'o247: begin  // ASHC, CIRC
        c.last = step == 2'd3;
        if (!step[1]) begin
          c.rd_ac = 1'b1;
          c.first = !step[0];
          c.sub = {1'b0, op[0] ? LG_CIRC : LG_ASHC};
          c.rd_next = step[0];
          c.ld = step[0] ? LD_LONG : LD_NONE;
        end else begin
          c.b = step[0] ? B_LO : B_HI;
          c.result = !step[0];
          c.wr_ac = 1'b1;
          c.next_ac = step[0];
        end
      end
      9'o245, 9'o246: begin  // ROTC, LSHC
        // The high word turned; the low word turned, with it; the high word
        // turned, with the low word.
        c.last = step == 2'd2;
        c.fn = FN_SHIFT;
        c.src_ac = 1'b1;
        c.rd_ac = 1'b1;
        c.rd_next = step[0];
        c.both = step == 2'd0;
        c.free = step != 2'd0;
        c.to_t = 1'b1;
        c.wr_ac = step != 2'd0;
        c.next_ac = step[1];
        c.sub = step == 2'd0 ? SH_ROT : op[0] ? SH_ROTC : step[0] ? SH_LSHC_HI : SH_LSHC_LO;
      end
      9'o251: begin  // BLT
        // The addresses; the last value of the AC; then a read and a write
        // for each word. The core gives `last`.
        c.last = 1'b0;
        c.rd_e = 1'b0;
        c.wr_e = 1'b0;
        unique case (step)
          2'd0: begin
            c.rd_ac = 1'b1;
            c.ld = LD_BLOCK;
          end
          2'd1: begin
            c.b = B_BLT;
            c.wr_ac = 1'b1;
            c.ld = LD_WAIT;
          end
          2'd2: begin
            c.adr = AD_SRC;
            c.rd_e = 1'b1;
            c.block = 1'b1;
            c.second = 1'b1;
          end
          2'd3: begin
            c.adr = AD_DST;
            c.block = 1'b1;
            c.b = B_KEEP;
            c.v = V_B;
            c.wr_e = 1'b1;
          end
        endcase
      end
      9'o102, 9'o103: begin  // XCTRI, XCTR
        c.known = !user;
        c.last = 1'b0;
        c.rd_e = 1'b1;
        c.ld = LD_XCT;
        c.xctr = 1'b1;
      end
      9'o704, 9'o705: begin  // UMOVE, UMOVEM
        c.known = io_legal;
        c.umove = 1'b1;
        c.rd_e = !op[0];
        c.wr_e = op[0];
        c.src_ac = op[0];
        c.rd_ac = op[0];
        c.wr_ac = !op[0];
      end
      9'o256: begin  // XCT
        c.last = 1'b0;
        c.ld = LD_XCT;
      end
      9'o260: begin  // PUSHJ
        c.wr_e = 1'b0;
        c.rd_e = 1'b0;
        if (indexed && step == 2'd0) begin
          c.last = 1'b0;
          c.hold_e = 1'b1;
        end else begin
          c.adr = AD_SP1;
          c.wr_e = 1'b1;
          c.v = V_PC;
          c.fn = FN_AOB;
          c.sub = AOB_PUSH;
          c.count = 1'b1;
          c.rd_ac = 1'b1;
          c.wr_ac = 1'b1;
          c.call = 1'b1;
          c.jump = 1'b1;
          c.to_held = 1'b1;
        end
      end
      9'o261, 9'o262: begin  // PUSH, POP
        c.last = step[0];
        c.rd_e = !step[0];
        c.wr_e = step[0];
        c.adr = op[0] ? step[0] ? AD_SP1 : AD_E : step[0] ? AD_E : AD_SP;
        c.rd_ac = step[0] || op[1];
        if (step[0]) begin
          c.b = B_KEEP;
          c.v = V_B;
          c.fn = FN_AOB;
          c.sub = op[0] ? AOB_PUSH : AOB_POP;
          c.count = 1'b1;
          c.down = !op[0];
          c.wr_ac = 1'b1;
        end
      end
      9'o263: begin  // POPJ
        c.adr = AD_SP;
        c.rd_e = 1'b1;
        c.wr_e = 1'b0;
        c.fn = FN_AOB;
        c.sub = AOB_POP;
        c.count = 1'b1;
        c.down = 1'b1;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.jump = 1'b1;
        c.to_b = 1'b1;
      end
      9'o267: begin  // JRA
        c.last = step[0];
        c.wr_e = 1'b0;
        c.rd_e = step[0];
        if (!step[0]) begin
          c.rd_ac = 1'b1;
          c.hold_e = 1'b1;
          c.ld = LD_BLOCK;
        end else begin
          c.adr = AD_SRC;
          c.wr_ac = 1'b1;
          c.jump = 1'b1;
          c.to_held = 1'b1;
        end
      end
      9'o240, 9'o241, 9'o242: begin  // ASH, ROT, LSH
        c.fn = FN_SHIFT;
        c.sub = {2'b0, mode};
        c.src_ac = 1'b1;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
      end
      9'o243: begin  // JFFO
        c.fn = FN_JFFO;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.next_ac = 1'b1;
        c.cond = 1'b1;
      end
      9'o250: begin  // EXCH
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.v = V_AC;
      end
      9'o252, 9'o253: begin  // AOBJP, AOBJN
        c.fn = FN_AOB;
        c.count = 1'b1;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.cond = 1'b1;
      end
      9'o254: begin  // JRST
        // HALT and XPCW are not here.
        c.jump = 1'b1;
        c.serial = ac[3:1] != 0;
        unique case (ac)
          4'o00, 4'o01: ;
          4'o02, 4'o10, 4'o12: begin  // JRSTF, JRST 10, JEN
            // The flags are in the index register, or in the last indirect
            // word, which is still the operand.
            if (ac[1]) begin
              c.fn = FN_FLAGS;
              c.sub = indexed ? LF_A : LF_B;
              c.b = B_KEEP;
              c.rd_ac = indexed;
              c.rd_x = 1'b1;
            end
            if (ac[3]) begin
              c.sys = SYS_DISMISS;
              c.sys_wr = 1'b1;
            end
            c.known = (!ac[1] || indexed || indirect || kept) && (!ac[3] || io_legal);
          end
          4'o05, 4'o06: begin  // XJRSTF, XJEN
            c.known = !ac[1] || !user;
            c.rd_e = 1'b1;
            if (!step[0]) begin
              c.last = 1'b0;
              c.jump = 1'b0;
              c.serial = 1'b0;
              c.to_t = 1'b1;
            end else begin
              c.adr = AD_E1;
              c.fn = FN_FLAGS;
              c.sub = LF_T;
              c.to_b = 1'b1;
              c.sys = SYS_DISMISS;
              c.sys_wr = ac[1];
            end
          end
          4'o14: begin  // SFM
            c.known = !user;
            c.jump = 1'b0;
            c.serial = 1'b0;
            c.wr_e = 1'b1;
            c.v = V_FLAGS;
          end
          default: c.known = 1'b0;
        endcase
      end
      9'o000, 9'o04?, 9'o05?, 9'o06?, 9'o07?: begin  // MUUO
        // Three words to the user process table, then the new PC word from it.
        c.last = step == 2'd3;
        c.phys = 1'b1;
        c.alone = step == 2'd0;
        c.wr_e = step != 2'd3;
        c.rd_e = step == 2'd3;
        unique case (step)
          2'd0: c.v = V_UUO;
          2'd1: c.v = V_PCU;
          2'd2: begin
            c.sys = SYS_UBR;
          end
          2'd3: begin
            c.fn = FN_FLAGS;
            c.sub = LF_EXEC;
            c.jump = 1'b1;
            c.to_b = 1'b1;
            c.serial = 1'b1;
          end
        endcase
      end
      9'o001, 9'o002, 9'o003, 9'o004, 9'o005, 9'o006, 9'o007, 9'o01?, 9'o02?, 9'o03?: begin  // LUUO
        // E, the store at 40, then the instruction at 41.
        c.last = 1'b0;
        c.rd_e = step[1];
        c.wr_e = step == 2'd1;
        c.v = V_UUO;
        c.hold_e = step == 2'd0;
        c.to_held = step == 2'd1;
        if (step != 2'd0) c.adr = step[1] ? AD_41 : AD_40;
        c.ld = step[1] ? LD_XCT : LD_NONE;
      end
      9'o700, 9'o701, 9'o702: begin
        c.rd_e = 1'b0;
        c.wr_e = 1'b0;
        c.known = io_legal;
        c.may_wr = op[1];  // 702 tests E for a write, also if E is not an address
        if (reads(op, ac) != SYS_NONE) begin
          c.sys = reads(op, ac);
          c.wr_e = 1'b1;
        end else if (writes(op, ac) != SYS_NONE) begin
          c.sys = writes(op, ac);
          c.sys_wr = 1'b1;
          c.serial = 1'b1;
          c.rd_e = op[0] && ac[0];  // WRUBR and WRPCST
        end else
          unique casez ({op[1:0], ac})
            {2'd0, 4'b?11?}: begin  // CONSZ and CONSO of the APR and of the PI system
              c.sys = ac[3] ? SYS_PI : SYS_APR;
              c.fn = FN_CONS;
              c.sub[0] = ac[0];
              c.skip = 1'b1;
            end
            {2'd1, 4'o00}: ;  // CLRCSH: there is no cache of the KS10
            {2'd2, 4'o07}: begin  // SPM
              c.last = step[1];
              c.adr = step[1] ? AD_E2 : step[0] ? AD_E1 : AD_E;
              c.sys = step[1] ? SYS_QUANTUM : step[0] ? SYS_DBR2 : SYS_DBR1;
              c.wr_e = 1'b1;
              c.free = step != 2'd0;  // the first store can change the index register
            end
            {2'd2, 4'o17}: begin  // LPMR
              c.last = step[1];
              c.adr = step[1] ? AD_E2 : step[0] ? AD_E1 : AD_E;
              c.rd_e = 1'b1;
              c.to_t = !step[1];
              c.sys = SYS_LPMR;
              c.sys_wr = step[1];
              c.serial = 1'b1;
            end
            default: c.known = 1'b0;
          endcase
      end
      // The I/O instructions of ITS (inout.50): read and write, for adapter 3,
      // for adapter 1, and for the address in C(E).
      9'o710, 9'o711, 9'o712, 9'o713, 9'o714, 9'o715, 9'o720, 9'o721, 9'o722, 9'o723, 9'o724, 9'o725: begin
        c.known = io_legal;
        c.rd_e = op[1];
        c.wr_e = 1'b0;
        c.rd_ac = op[2:0] > 3'd2;
        c.wr_ac = op[2:0] <= 3'd2;
        c.io = 1'b1;
        c.io_byte = op[4];
        c.alone = 1'b1;
        c.serial = 1'b1;
      end
      9'o255: begin  // JFCL
        c.fn = FN_JFCL;
        c.cond = 1'b1;
      end
      9'o264: begin  // JSR
        c.v = V_PC;
        c.wr_e = 1'b1;
        c.jump = 1'b1;
        c.past_e = 1'b1;
        c.call = 1'b1;
      end
      9'o265: begin  // JSP
        c.fn = FN_PC;
        c.wr_ac = 1'b1;
        c.jump = 1'b1;
        c.call = 1'b1;
      end
      9'o266: begin  // JSA
        c.fn = FN_JSA;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.wr_e = 1'b1;
        c.v = V_AC;
        c.jump = 1'b1;
        c.past_e = 1'b1;
      end
      9'o27?: begin  // ADD, SUB
        c.fn = FN_ADD;
        c.minus = op[2];
        c.rd_ac = 1'b1;
        c.wr_ac = mode != 2'd2;
      end
      9'o30?, 9'o31?: begin  // CAI, CAM
        c.rd_ac = 1'b1;
        c.skip = op[2:0] != 0;
      end
      9'o32?: begin  // JUMP
        c.src_ac = 1'b1;
        c.rd_ac = 1'b1;
        c.cond = op[2:0] != 0;
      end
      9'o33?: begin  // SKIP
        c.wr_ac = ac != 0;
        c.skip = op[2:0] != 0;
      end
      9'o34?, 9'o36?: begin  // AOJ, SOJ
        c.fn = FN_ADD;
        c.minus = op[4];
        c.count = 1'b1;
        c.down = op[4];
        c.one = 1'b1;
        c.src_ac = 1'b1;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.cond = op[2:0] != 0;
      end
      9'o35?, 9'o37?: begin  // AOS, SOS
        c.fn = FN_ADD;
        c.minus = op[4];
        c.one = 1'b1;
        c.wr_ac = ac != 0;
        c.skip = op[2:0] != 0;
      end
      9'o4??: begin  // the Boolean functions
        c.fn = FN_LOGIC;
        c.sub = op[5:2];
        // SETZ, SETM, SETCM and SETO do not use the AC.
        c.rd_ac = !(op[5:2] inside {4'o00, 4'o03, 4'o14, 4'o17});
        c.wr_ac = mode != 2'd2;
      end
      9'o5??: begin  // the halfwords
        c.fn = FN_HALF;
        c.sub = op[5:2];
        c.src_ac = mode == 2'd2;
        c.rd_ac = mode == 2'd2 || !mode[1] && op[4:3] == 0;
        c.wr_ac = !mode[1] || mode[0] && ac != 0;
      end
      9'o6??: begin  // the tests
        c.fn = FN_TEST;
        c.sub = {1'b0, op[5:4], op[0]};
        c.rd_ac = 1'b1;
        c.wr_ac = op[5:4] != 0;
        c.skip = op[2:1] != 0;
      end
      default: c.known = 1'b0;
    endcase
    c.direct = c.known && c.jump && !indexed && !c.past_e && !c.to_b && c.adr != AD_SRC && !c.serial;
  end
endmodule
