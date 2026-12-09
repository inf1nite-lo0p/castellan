"""Unit tests for the brain's decision rules (no game needed).

    python test_brain.py
"""
from brain import decide

CALM = {"food": 0, "tax": 0, "crowding": 0, "fear_factor": 0, "religion": 0, "ale": 0, "coming_month": 0}


def state(pop=70, red=False, gold=5000, tax=3, rations=2, **reasons):
    return {"popularity": pop, "popularity_red": red, "gold": gold, "tax": tax, "rations": rations,
            "reasons": {**CALM, **reasons}}


CASES = [
    ("happy and steady: raise taxes", state(pop=95, coming_month=1), ("tax", 4)),
    ("happy but at max tax: hold", state(pop=95, tax=5, coming_month=1), (None, None)),
    ("happy but slowly falling: hold (no flip-flop)", state(pop=85, tax=5, coming_month=-1), (None, None)),
    ("falling below comfort with taxes: lower tax", state(pop=72, tax=5, coming_month=-1), ("tax", 4)),
    ("falling because of food on half rations: rations up", state(pop=70, rations=1, coming_month=-1, food=-1), ("rations", 2)),
    ("food hurts but rations already full, taxes on: lower tax", state(pop=70, tax=4, coming_month=-1, food=-1), ("tax", 3)),
    ("low, no taxes, rich: bribe", state(pop=40, red=True, tax=3, gold=5000), ("tax", 2)),
    ("low, no taxes, broke: nothing", state(pop=40, red=True, tax=3, gold=200), (None, None)),
    ("middle and steady: hold", state(pop=70), (None, None)),
    ("unreadable popularity but red: treat as low", state(pop=None, red=True, tax=5), ("tax", 4)),
]


def main():
    ok = 0
    for name, st, want in CASES:
        st["reasons"].pop("tax_", None)
        got = decide(st)[:2]
        ok += got == want
        print(f"{'ok  ' if got == want else 'FAIL'} {name}: {got} ({decide(st)[2]})")
    print(f"\n{ok}/{len(CASES)} correct")


if __name__ == "__main__":
    main()
