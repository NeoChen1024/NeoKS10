// The decoder of the pipelined core. The use of E comes from the dispatch
// ROM of spec/instructions.toml (rtl/gen/pdp10_ops_pkg.sv); the rest comes
// from the regular form of the opcodes (PRM 1982, chapter 2).
module pdp10_decode
  import pdp10_pkg::*;
  import pdp10_ops_pkg::*;
(
    input  logic [8:0] op,
    input  logic [3:0] ac,
    output ctl_t       c
);
  logic [1:0] mode;  // basic, immediate, memory, both or self
  assign mode = op[1:0];

  always_comb begin
    c = '0;
    c.known = 1'b1;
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
      9'o240, 9'o241, 9'o242: begin  // ASH, ROT, LSH
        c.fn = FN_SHIFT;
        c.sub = {2'b0, mode};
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
        c.ac_to_e = 1'b1;
      end
      9'o252, 9'o253: begin  // AOBJP, AOBJN
        c.fn = FN_AOB;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.cond = 1'b1;
      end
      9'o254: begin  // JRST
        c.known = ac[3:1] == 0;
        c.jump = 1'b1;
      end
      9'o255: begin  // JFCL
        c.fn = FN_JFCL;
        c.cond = 1'b1;
        c.serial = 1'b1;
      end
      9'o264: begin  // JSR
        c.fn = FN_PC;
        c.wr_e = 1'b1;
        c.jump = 1'b1;
        c.past_e = 1'b1;
        c.serial = 1'b1;
      end
      9'o265: begin  // JSP
        c.fn = FN_PC;
        c.wr_ac = 1'b1;
        c.jump = 1'b1;
        c.serial = 1'b1;
      end
      9'o266: begin  // JSA
        c.fn = FN_JSA;
        c.rd_ac = 1'b1;
        c.wr_ac = 1'b1;
        c.wr_e = 1'b1;
        c.ac_to_e = 1'b1;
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
  end
endmodule
