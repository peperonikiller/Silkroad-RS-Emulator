"""Why the server leaves a quest of the client data out. Used by quest_coverage.py.

Every quest without a rule needs a reason here. A reason names what is closed
or what the client data does not say.
"""
LEVEL_CAP = 110
HAROERIS = "Hunts Haroeris, which has no place in the client data. The configuration can name one"
WEEKEND = "An event gift of So-Ok, once in the named hour of Friday, Saturday and Sunday. The rule is clear, but whether this event runs is a decision of the owner"
VIPER = "Follows quest 304, whose scene with ShinMoo is not in the client data"
SCENE = "A played scene in a place of its own. The client has the words, but not the course, the companions or the end of the duel with ShinMoo"

REASONS = {
    "1": "A guide entry, not a quest",
    "304": SCENE,
    "305-312": VIPER,
    "420-423": WEEKEND,
    "556": HAROERIS,
    "557": "Follows quest 556",
    "558": "Follows quest 557",
    "826 876": "Every monster of level 111 and above stands in Arabia, the Sky Temple or a dungeon above level 110, and those are closed",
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
