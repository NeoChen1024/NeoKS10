# Two instructions in each clock

The plan for the pipelined core ([`core.md`](core.md)) to start two instructions in one
clock. "Points decided" has the decisions of 2026-12-25. Step 1 is complete ("The timing
experiment"). The other steps wait ("Points decided", 5).

## Terms

| Term | Meaning |
|---|---|
| Pair | Two instructions, one after the other in the program, that D starts in the same clock |
| Lane | The part of the stages A, M, X and W for one of the two instructions |
| Test instruction | An instruction that does not refer to the memory and writes no AC: JRST to Y, JUMPx, CAIx, TRNx, TLNx, TDNx with an AC as its operand |
| Queue | The instructions between F and D, in the order that the fetch predicts |
| Over a skip | A pair of a skip that skips and the instruction at PC+2 |

## What the numbers say

**[measured]** 2026-12-25, in simulation, the work of `make its-boot-core` without the
idle loop of ITS: 21 million instructions, 2.59 clocks for each one. 90 % of the
instructions have one pass and are not serial. The number of pairs is a count in the order of the program.
The clocks and the speed are an **[estimate]** from it: each pair saves one clock.

| Which pairs | Instructions that are the second one of a pair | Clocks for each instruction | Speed |
|---|---|---|---|
| The second one is a test instruction | 9.9 % | 2.49 | 1.04 |
| **One of the two is a test instruction** | 15.8 % | 2.43 | 1.065 |
| The same, also over a skip | 20.4 % | 2.38 | 1.086 |
| One of the two does not refer to the memory | 22.6 % | 2.36 | 1.096 |
| The same, also over a skip | 28.8 % | 2.30 | 1.125 |
| The same, and two results go to an even and an odd AC | 24.4 % | 2.35 | 1.104 |
| Any two, also over a skip | 33.9 % | 2.25 | 1.151 |

Why an instruction is not the second one of a pair, any two and over a skip:

| Reason | Instructions |
|---|---|
| The first one jumps | 19.5 % |
| The second one needs the result of the first one | 16.2 % |
| The first one has more work than one pass, or is serial | 9.9 % |
| The second one has | 7.7 % |

- **The limit is 1.15**, with each kind of pair and two references in each clock. The
  model of [`perf-model.md`](perf-model.md) gives 1.07 to 1.26 for its seven programs
  **[estimate]**. The programs of FORTRAN are at 1.07 to 1.14.
- Pairs do not change the clocks of the other causes: the later passes, the misses,
  the waits. These are more than half of the clocks.

## The timing experiment

**[measured]** 2026-12-25: a prototype of step 1, in simulation and as routed designs
for 10 ns. It has the fetch of two words, a queue of 4 instructions, and a lane for a
test instruction that comes after the instruction in the other lane. It agrees with
`ks10-core-soft` on the random programs and on the ITS boot. It is not in the tree.

| Core | Clocks for each instruction | Slack at 10 ns | LUTs |
|---|---|---|---|
| One lane, step P7 with the return addresses | 2.590 | +0.15 ns | 11100 |
| The fetch of two words and the queue, one lane | 2.600 | −0.19 ns | 11900 |
| And the lane for tests | 2.570 | −0.09 ns | 12100 |

- **The timing is near the goal, but does not meet it.** The first limit was the path from
  the table of targets to the next address. With a tag of 6 bits in place of 10, the limit
  is the compare of a store with each instruction in the queue and the lanes. The slack of the second
  row is for the tag of 10 bits.
- **The gain is small.** 9.0 % of the instructions are in the second lane, but each one
  saves about a third of a saves about a third of a clock, not a clock. The estimate of "What the numbers say" is
  too high.
- The cause: the next instruction starts earlier, but then waits for the same word or
  for the fetch. The instructions of a wrong fetch also use the clocks.

The model of [`perf-model.md`](perf-model.md) has the same rules in its candidates
"core" **[estimate]**. It has no limit for the words of the fetch, so its numbers are also too high:

| Speed against one lane | Boot | MIDAS | MacLisp | FORTRAN, four programs |
|---|---|---|---|---|
| The second one is a test | 1.04 | 1.03 | 1.02 | 1.00 to 1.01 |
| One of the two is a test, also over a skip | 1.10 | 1.06 | 1.05 | 1.01 to 1.02 |
| Any two, one reference, also over a skip | 1.16 | 1.09 | 1.10 | 1.03 to 1.07 |
| Any two, also over a skip | 1.19 | 1.12 | 1.12 | 1.05 to 1.09 |
| One lane, with early results | 1.02 | 1.05 | 1.06 | 1.00 to 1.03 |

"Early results" is in one lane: a word that MOVE reads goes to a later address adder at the
end of M, before X.

## What a second lane needs

The core of step P7 uses about one fifth of the LUTs and less than one third of the
block RAM of the chip. So the place is not the limit. The limit is the time: the slack
at 100 MHz is 0.1 to 0.2 ns, and 65 to 85 % of the longest paths is in the wires.

| Part | One of the two is a test instruction | One of the two has no memory reference | Any two |
|---|---|---|---|
| Fetch: two words in each clock, and a buffer | Yes | Yes | Yes |
| D: a second decoder, and the compare of the ACs of the two | A small one | Yes | Yes |
| Read ports of the ACs, now 4 copies | 1 more | 2 more | 3 more |
| A second write port of the ACs | No | Yes | Yes |
| More sources of the bypass, to each operand and address | None | 1 more, from X and from W | 2 more |
| A second page table read and a second port of the data cache | No | No | Yes |
| A second record in one clock | Yes | Yes | Yes |

The second column is the important one. A test instruction has no result. So the bypass
and the write of the ACs, which are the long paths of the core, do not change. This
lane gives about half of the possible gain.

### The fetch

- The copy of the cache for the instructions gets two halves, for the even and the odd
  words. The two halves give the words at PC and PC+1 in the same clock, also
  if PC is odd. The number of block RAMs stays the same.
- The table of targets gets the same two halves.
- A buffer between F and D keeps the words that D did not take. Without it, only pairs
  at an even address are possible: 14 % in place of 22.6 %, with one reference.
- The risk: the choice of the words for D is new logic before the decoder. If it does
  not fit, it needs a stage. Then each wrong fetch costs one clock more, about 0.05
  clocks for each instruction.

### Pairs from the queue

**[measured]** 2026-12-25, the same work. Here the test instruction has no index register
and no operand at E. The queue has the instructions in the predicted order, so the
instruction after a predicted jump can be in a pair with it.

| Which pairs | Not after a taken jump | From the queue |
|---|---|---|
| The second one is a test instruction | 9.4 % | 13.9 % |
| One of the two is a test instruction | 13.3 % | 20.3 % |
| The same, also with an AC as the operand at E | 15.7 % | 23.1 % |

- The queue gives the pairs over a skip without a third word from the fetch.
- 4 of the 6 % between the first two rows have a skip as the first instruction.

### The order and the events

- The two instructions of a pair end in the same clock in W. Their record has the
  count 2, which the interface already permits.
- Only the first one can be in place of an interrupt or a trap, or stop for the PS. If
  the second one has an event, D starts it alone.
- A page fail of the first one removes the second one. A test instruction has no page
  fail.
- Near the limit of the instruction count, D starts one instruction at a time, as now.
- `ks10-core-soft` does not change. The comparison checks the two instructions one
  after the other.

## What a single lane can still gain

**[measured]** 2026-12-25, the same work after "The clears of the page table"
([`core.md`](core.md)), 2.21 clocks for each instruction:

| Cause | Clocks for each instruction |
|---|---|
| An operand or a word of the program that is not in the cache | 0.28 |
| Bytes: ILDB, LDB, IDPB, DPB, IBP | 0.12 |
| BLT | 0.12 |
| XCT | 0.08 |
| A jump or a skip that the table of targets does not know | 0.16 |

- **A faster BLT needs faster writes to the memory.** 74 % of its words are in a BLT of more
  than 256 words. The core stores one word in 1 clock (the same word) or 2 clocks (a copy), and
  the port of the memory takes one word in about 2 clocks. With a memory that takes
  one word in each clock, the simulation gives 2.18.
- A cache of 32 Ki words gives 4 % fewer clocks. A build for 10 ns has a slack of −0.38 ns.
- An instruction with more than one pass is in no pair. If an XCT or a byte instruction
  gets one pass, more pairs are possible.

## Steps

| Step | Contents | Check |
|---|---|---|
| 1 | The timing experiment: the fetch of two words with its buffer, and a lane for test instructions, in the core with a parameter | The slack at 10 ns, the shortest period with 8 ns to reach |
| 2 | The fetch of two words, still one instruction in each clock | The comparisons, the clocks |
| 3 | The lane for test instructions | The same, and a table of the clocks of pairs |
| 4 | Pairs over a skip | The same |
| 5 | A measurement decides about a lane with results | |

If step 1 does not meet 10 ns, the work for a single lane comes in its place.

## Points decided

Decided on 2026-12-25.

1. **The kind of the second lane.** Only test instructions first. Reason: it
   gives about half of the gain, without a change of the bypass and the write
   ports. The other kinds stay possible.
2. **The order.** The timing experiment first, then XCT and the bytes, then
   step 2. Reason: XCT and the bytes help each program at once, and the experiment tells
   if the rest is possible.
3. **Pairs over a skip.** After the simple pairs, as step 4.
4. **The clock.** 100 MHz stays the limit of each step. A lane that needs a
   slower clock must gain more than it loses.
5. **The steps after the experiment wait.** Reason: the lane for tests gives 1 %. The
   steps for a single lane give more ([`core.md`](core.md)): "The words for D" 2.4 %, and
   "The counts for an address" 5 %. A new estimate decides between no second
   lane and a lane for each instruction with one reference in a pair. The model gives that
   lane 3 to 16 % **[estimate]**. It has the cost of the column "One of the two has no
   memory reference".
