/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The guest memory of steps R1c and R2c (docs/pl-core.md): WORDS words of
// 36 bits in block RAM. Port A answers the memory port of the core; port B
// is the port of the PS (the memory GUEST of the register block). Step R3
// replaces it with the memory bridge.
//
// Each word has the fill word of the core at power on, as the main memory
// of the model (`Machine::new`).
//
// Port A takes a request in the idle state, and answers it from registers:
// a read 4 clocks after the clock of the request, a write 1 clock after it,
// each plus `wait_clocks`. In the clock of the answer it takes no request;
// it takes the next one in the clock after. The result of the core does not
// depend on these times (decision 3 of docs/pl-core.md). The core asks only
// for words below WORDS: its parameter MEM_WORDS is WORDS, and a word at
// MEM_WORDS or above is a nonexistent memory of the core (step R2c). So
// port A takes the low bits of the address only.
module ks10_gmem #(
    parameter logic [35:0] FILL_WORD = 36'h0,
    parameter int          WORDS     = 65536
) (
    input  logic        clk,
    // Port A: the memory port of the core.
    input  logic        mem_req,
    input  logic        mem_we,
    /* verilator lint_off UNUSEDSIGNAL */
    input  logic [21:0] mem_address,  // below WORDS
    /* verilator lint_on UNUSEDSIGNAL */
    input  logic [35:0] mem_wdata,
    output logic        mem_ack,
    output logic [35:0] mem_rdata = '0,
    input  logic [3:0]  wait_clocks,
    // Port B: the PS. A read gives the word one clock after its address.
    input  logic [$clog2(WORDS)-1:0] b_addr,
    input  logic        b_we,
    input  logic [35:0] b_wdata,
    output logic [35:0] b_rdata
);
  localparam int AW = $clog2(WORDS);

  (* ram_style = "block" *) logic [35:0] ram[WORDS] = '{default: FILL_WORD};

  localparam logic [1:0] IDLE = 2'd0, BUSY = 2'd1, ACK = 2'd2;
  logic [1:0] state = IDLE;
  logic [4:0] count = '0;
  logic [AW-1:0] a_q = '0;
  logic we_q = 1'b0;
  logic [35:0] wd_q = '0;

  assign mem_ack = state == ACK;

  // Port A of the block RAM: the address of the request from the clock
  // after the request, the write in the clock of the answer.
  logic [35:0] a_dout;
  /* verilator lint_off MULTIDRIVEN */
  always_ff @(posedge clk) begin
    if (state == ACK && we_q) ram[a_q] <= wd_q;
    a_dout <= ram[a_q];
  end
  always_ff @(posedge clk) begin
    if (b_we) ram[b_addr] <= b_wdata;
    b_rdata <= ram[b_addr];
  end
  /* verilator lint_on MULTIDRIVEN */

  // The clocks from the request to the answer, less 1: a write takes 1
  // clock, a read 4.
  logic [4:0] first;
  assign first = 5'(wait_clocks) + (mem_we ? 5'd0 : 5'd3);

  always_ff @(posedge clk) begin
    mem_rdata <= a_dout;
    case (state)
      IDLE:
      if (mem_req) begin
        a_q <= mem_address[AW-1:0];
        we_q <= mem_we;
        wd_q <= mem_wdata;
        count <= first;
        state <= first == 5'd0 ? ACK : BUSY;
      end
      BUSY: begin
        count <= count - 5'd1;
        if (count == 5'd1) state <= ACK;
      end
      default: state <= IDLE;
    endcase
  end

endmodule
