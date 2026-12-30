"""Why the server leaves a quest of the client data out. Used by quest_coverage.py.

Every quest without a rule needs a reason here. A reason names what is closed
or what the client data does not say.
"""
LEVEL_CAP = 110

REASONS = {
    "1": "A guide entry, not a quest",
    "826 876": "Its monsters have level 111 to 120. They stand in the field of Jupiter, which needs a server with a highest level of 111 or more",
    "1121 1127": "Only a notice. It has no receiver and no reward",
}


def reasons():
    found = {}
    for quests, reason in REASONS.items():
        for part in quests.split():
            low, _, high = part.partition("-")
            for quest in range(int(low), int(high or low) + 1):
                if quest in found:
                    raise ValueError((quest, "has two reasons"))
                found[quest] = reason
    return found


def reason(quest, level):
    if level > LEVEL_CAP:
        return f"Above level {LEVEL_CAP}"
    return reasons()[quest]
