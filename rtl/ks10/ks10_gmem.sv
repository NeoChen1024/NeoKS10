/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The guest memory of step R1c (docs/pl-core.md): WORDS words of 36 bits in
// block RAM. Port A answers the memory port of the core; port B is the port
// of the PS (the memory GUEST of the register block). Step R3 replaces it
// with the memory bridge.
//
// Each word has the fill word of the core at power on, as the main memory
// of the model (`Machine::new`).
//
// Port A takes a request in the idle state, and answers it from registers:
// a read 4 clocks after the clock of the request, a write 1 clock after it,
// each plus `wait_clocks`. In the clock of the answer it takes no request;
// it takes the next one in the clock after. The result of the core does not
// depend on these times (decision 3 of docs/pl-core.md). A word at 2^19
// (2000000 octal) or above is nonexistent memory: the answer comes 1 clock
// after the request, with data 0, the write is lost, and `nxm` is 1 in the
// clock of the answer. A word from WORDS to 2^19 - 1 gets the same answer
// with `range`: the memory of the board is smaller than that of the model.
module ks10_gmem #(
    parameter logic [35:0] FILL_WORD = 36'h0,
    parameter int          WORDS     = 16384
) (
    input  logic        clk,
    // Port A: the memory port of the core.
    input  logic        mem_req,
    input  logic        mem_we,
    input  logic [21:0] mem_address,
    input  logic [35:0] mem_wdata,
    output logic        mem_ack,
    output logic [35:0] mem_rdata = '0,
    input  logic [3:0]  wait_clocks,
    output logic        nxm,
    output logic        range,
    // Port B: the PS. A read gives the word one clock after its address.
    input  logic [$clog2(WORDS)-1:0] b_addr,
    input  logic        b_we,
    input  logic [35:0] b_wdata,
    output logic [35:0] b_rdata
);
  localparam int AW = $clog2(WORDS);
  localparam int NXM_WORDS = 1 << 19;  // ks10_machine::MEMORY_WORDS

  (* ram_style = "block" *) logic [35:0] ram[WORDS] = '{default: FILL_WORD};

  localparam logic [1:0] IDLE = 2'd0, BUSY = 2'd1, ACK = 2'd2;
  logic [1:0] state = IDLE;
  logic [4:0] count = '0;
  logic [21:0] a_q = '0;
  logic we_q = 1'b0;
  logic [35:0] wd_q = '0;

  logic in_mem, in_model, take;
  assign in_mem = 32'(a_q) < WORDS;
  assign in_model = 32'(a_q) < NXM_WORDS;
  assign take = state == IDLE && mem_req;

  assign mem_ack = state == ACK;
  assign nxm = state == ACK && !in_model;
  assign range = state == ACK && in_model && !in_mem;

  // Port A of the block RAM: the address of the request from the clock
  // after the request, the write in the clock of the answer.
  logic [35:0] a_dout;
  /* verilator lint_off MULTIDRIVEN */
  always_ff @(posedge clk) begin
    if (state == ACK && we_q && in_mem) ram[a_q[AW-1:0]] <= wd_q;
    a_dout <= ram[a_q[AW-1:0]];
  end
  always_ff @(posedge clk) begin
    if (b_we) ram[b_addr] <= b_wdata;
    b_rdata <= ram[b_addr];
  end
  /* verilator lint_on MULTIDRIVEN */

  // The clocks from the request to the answer, less 1: a write or an
  // answer without data takes 1 clock, a read 4.
  logic [4:0] first;
  assign first = 5'(wait_clocks) + (mem_we || mem_address[21:AW] != '0 ? 5'd0 : 5'd3);

  // The data register is 0 from the clock after the request of a word
  // outside the memory, so that its answer 1 clock after the request has
  // data 0.
  always_ff @(posedge clk) begin
    mem_rdata <= (take ? mem_address[21:AW] == '0 : in_mem) ? a_dout : 36'h0;
    case (state)
      IDLE:
      if (mem_req) begin
        a_q <= mem_address;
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
