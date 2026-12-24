"""Why the server leaves a quest of the client data out. Used by quest_coverage.py.

Every quest without a rule needs a reason here. A reason names what is closed
or what the client data does not say.
"""
LEVEL_CAP = 110
TEST_ARENA = "Starts in the Test Arena, an instance the server does not have"
AFTER_ARENA = "Follows the Test Arena quest, and the client has no reward row for it"
TOMB = "Needs the instances of the Pharaoh's Tomb"
SHRINE = "Pays points of the temple contest between the job unions, which the server does not have"
ZENITH = "The text presumes the Blue Berserk of the Test Arena quests, but the client data names no condition"
WORLD = "Needs the Forgotten World, which is closed"
MARKET = "Opens a trade market for merchants only. The server has no merchant job, and the texts do not say what opens"
LAMP = "The reward is a random draw, and the client has no chances for it"
WEEKEND = "Event quest. The client names the hour, but not the days or the rules"
EXCHANGE = "The monster that drops the spoils stands nowhere in the client data"
ALLIANCE = "Collects Marks of Alliance, the reward of quest 96"
VIPER = "Follows quest 298, which asks to capture a living monster"

REASONS = {
    "1": "A guide entry, not a quest",
    "29": "The client marks it as not available",
    "224 398": "Belongs to a premium item, and the drop of the seeds and fruits is not in the texts",
    "39": "Must be done within 4 days, and the texts do not say if these are real days or game days",
    "40-43": "Follows quest 39",
    "91": "Collects vouchers, but the client data names neither the number nor the monsters",
    "92": "Follows quest 91",
    "96": "Follows quest 92",
    "128": "Asks for a party with shared experience and items that makes crystals. The recipe is not in the texts",
    "129-130": "Follows quest 128",
    "131": "Asks to capture a living monster with bait. The server has no such objective",
    "137": "Waits two months of game time, and the length of a month is not in the texts",
    "138-139 142": "Follows quest 137",
    "140": "Asks to use an item on seven peaks. The places are not in the texts",
    "141": "Asks a party to summon Demon Shaitan. The fight is not in the client data",
    "162": "The Slave Watchers to hunt are not in the client data",
    "211-213": MARKET,
    "265": "Asks to capture a thief alive. The server has no such objective",
    "276": "Asks a party to summon the tomb generals. The summoned waves are not in the client data",
    "277": "Follows quest 276",
    "286": "Asks to dig with pickaxes that can break. The places and chances are not in the texts",
    "287": "Follows quest 286",
    "294": "The four guardian beasts have to be woken deep in the tomb, which is closed there",
    "298": "Asks to capture a living monster with a powder. The server has no such objective",
    "299-312": VIPER,
    "346 354 360 368": TEST_ARENA,
    "347-353 355-359 361-367 369-373": AFTER_ARENA,
    "374-376": ALLIANCE,
    "377-384": EXCHANGE,
    "418": "Asks to use an item in front of the Donwhang cave. The exact place is not in the texts",
    "420-423": WEEKEND,
    "540-544 552-557": TOMB,
    "545-551 558": "Follows a quest that needs the instances of the Pharaoh's Tomb",
    "574-578 585-589 598-602": TOMB,
    "613-617 619-623 631-635 637-641": SHRINE,
    "643 651 660-662 664-666": "Belongs to a chain that needs the instances of the Pharaoh's Tomb",
    "644-650 652-658": TOMB,
    "659 663": ZENITH,
    "717 720-757 759-784 786-799 801-814": WORLD,
    "826 876": "The monsters of level 111 and above stand in places that are closed",
    "1116 1122": "A tutorial step without a reward, and the client has no speech for it",
    "1117 1123": "Needs the free potions of the Medicine Supplier. Their number is not in the client data",
    "1121 1127": "Only a notice. It has no receiver and no reward",
    "1685-1704": LAMP,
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
