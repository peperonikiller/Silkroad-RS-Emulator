"""Why the server leaves a quest of the client data out. Used by quest_coverage.py.

Every quest without a rule needs a reason here. A reason names what is closed
or what the client data does not say.
"""
LEVEL_CAP = 110
HAROERIS = "Hunts Haroeris, which has no place in the client data. The configuration can name one"
TALISMANS = "Collects the talismans of the Forgotten World. Where they drop is not in the client data, and the server has no collection book"
MARKET = "Opens a trade market for merchants only. The server has no merchant job, and the texts do not say what opens"
WEEKEND = "An event gift of So-Ok, once in the named hour of Friday, Saturday and Sunday. The rule is clear, but whether this event runs is a decision of the owner"
EXCHANGE = "The monster that drops the spoils stands nowhere in the client data"
VIPER = "Follows quest 304, whose scene with ShinMoo is not in the client data"
SCENE = "A played scene in a place of its own. The client has the words, but not the course, the companions or the end of the duel with ShinMoo"

REASONS = {
    "1": "A guide entry, not a quest",
    "29": "The client marks it as not available",
    "224 398": "Belongs to a premium item, and the drop of the seeds and fruits is not in the texts",
    "162": "The Slave Watchers to hunt are not in the client data",
    "211-213": MARKET,
    "304": SCENE,
    "305-312": VIPER,
    "377-384": EXCHANGE,
    "420-423": WEEKEND,
    "556": HAROERIS,
    "557": "Follows quest 556",
    "558": "Follows quest 557",
    "717 757 784 799": TALISMANS,
    "806": "The Ghost Curse to hunt stands nowhere in the client data",
    "826 876": "The monsters of level 111 and above stand in places that are closed",
    "1116 1122": "A tutorial step without a reward, and the client has no speech for it",
    "1117 1123": "Needs the free potions of the Medicine Supplier. Their number is not in the client data",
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
