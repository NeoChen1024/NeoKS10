// The signals of the front panel in the order of the lamps (spec/panel.toml).
/* verilator lint_off ASCRANGE */  // lamp 0 is the first one
module panel_signals
  import panel_pkg::*;
  import pdp10_pkg::*;
  import core_regmap_pkg::*;
(
    input  logic             clk,
    input  logic [30:0]      pc_word,  // the flags and the PC
    input  view_t            view,
    input  logic [31:0]      ps,       // the register PANEL
    output logic [0:LAMPS-1] lamps
);
  // Bit n of a PC word.
  function automatic logic flag(input int n);
    return pc_word[30-n];
  endfunction
  logic user;
  assign user = flag(5);
  always_ff @(posedge clk) begin
    lamps[FIRST_FLAGS+:COUNT_FLAGS] <= {
      flag(0), flag(1), flag(2), flag(3), flag(11), flag(12), flag(4), flag(6), flag(9), flag(10)
    };
    lamps[FIRST_APR_FLAGS+:COUNT_APR_FLAGS] <= view.apr_flags;
    lamps[FIRST_AC_BLOCK+:COUNT_AC_BLOCK] <= view.block;
    lamps[FIRST_PAGING] <= view.paging;
    lamps[FIRST_DISK+:COUNT_DISK] <= ps[PANEL_DISK_LSB+:PANEL_DISK_WIDTH];
    lamps[FIRST_TAPE+:COUNT_TAPE] <= ps[PANEL_TAPE_LSB+:PANEL_TAPE_WIDTH];
    lamps[FIRST_LINES+:COUNT_LINES] <= ps[PANEL_LINES_LSB+:PANEL_LINES_WIDTH];
    lamps[FIRST_CHAOS+:COUNT_CHAOS] <= ps[PANEL_CHAOS_LSB+:PANEL_CHAOS_WIDTH];
    lamps[FIRST_IMP+:COUNT_IMP] <= ps[PANEL_IMP_LSB+:PANEL_IMP_WIDTH];
    lamps[FIRST_PI_ACTIVE+:COUNT_PI_ACTIVE] <= view.pi_active;
    lamps[FIRST_PI_IN_PROGRESS+:COUNT_PI_IN_PROGRESS] <= view.pi_progress;
    lamps[FIRST_PI_ON] <= view.pi_on;
    lamps[FIRST_MODE+:COUNT_MODE] <= {!user, user};
    lamps[FIRST_STOP+:COUNT_STOP] <= ps[PANEL_STOP_LSB+:PANEL_STOP_WIDTH];
    lamps[FIRST_RUN] <= ps[PANEL_RUN_LSB];
    lamps[FIRST_POWER] <= 1'b1;
    lamps[FIRST_BUS_PI_REQUEST+:COUNT_BUS_PI_REQUEST] <= view.bus;
    lamps[FIRST_PI_REQUEST+:COUNT_PI_REQUEST] <= view.pi_requested;
    lamps[FIRST_PI_OK] <= (view.pi_progress | view.pi_requested | view.bus) == 0;
    lamps[FIRST_PC+:COUNT_PC] <= pc_word[17:0];
    {lamps[FIRST_INSTRUCTION+:COUNT_INSTRUCTION], lamps[FIRST_ACCUMULATOR+:COUNT_ACCUMULATOR],
     lamps[FIRST_INDIRECT], lamps[FIRST_INDEX+:COUNT_INDEX]} <= view.word[35:18];
    lamps[FIRST_ADDRESS+:COUNT_ADDRESS] <= view.e;
    lamps[FIRST_MEMORY_DATA+:COUNT_MEMORY_DATA] <= view.data;
  end
endmodule
