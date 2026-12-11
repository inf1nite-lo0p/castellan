"""Recipe lab for crossbows / pikes / maces (econ9 step 4): mech/work_shops town making crossbows (fletcher),
pikes (poleturner) and maces (blacksmith) from tick 1110 (`make 50 18`, `make 82 20`, `make 83 21`), iron and
wood kept supplied; recorded with v4_stage_rec's snapshot every 8 ticks at full speed.

    python3 -m mech.v4_phasecheck_lab PID [UNTIL]      -> SCRATCH/v4_pc_lab.pkl.gz
"""
import sys
from mech.lab import Lab
from mech.v4_stage_rec import record
from mech import work_shops

ACTS = [(1110, "make 50 18"), (1111, "make 82 20"), (1112, "make 83 21"), (3500, "pending 1 iron 4"),
        (6000, "market buy wood 5"), (6001, "market buy wood 5"), (9500, "pending 1 iron 6"),
        (11000, "market buy wood 5"), (13000, "pending 1 iron 6")]

if __name__ == "__main__":
    until = int(sys.argv[2]) if len(sys.argv) > 2 else 16000
    record(Lab(int(sys.argv[1])), work_shops.steps() + ACTS, 1181, until, "pc_lab")
