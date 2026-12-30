"""Generate the 1.696 quests that repeat, send the player around, belong to a
job or ask for something outside of a quest.

Run python tools/more_quests.py PATH_TO_TEXTDATA [--check].
The tables below say which quests are offered and which speeches they use. The
targets, amounts, people, repeat limits and rewards come from the client data.
unoffered_quests.py has the reason for each quest that is left out.
"""
import argparse
import collections
import re
from pathlib import Path
from regional_quests import RACES, require

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / 'silkroad-agent/src/game/more_quests_data.rs'
# Our own places for the monsters that the client data places nowhere.
LOCAL_PLACES = ROOT / 'silkroad-agent/data/local-quest-places.tsv'


def ids(text):
    for part in text.split():
        low, _, high = part.partition('-')
        yield from range(int(low), int(high or low) + 1)


def speeches(offer=1, again=None, accepted=2, refused=3, progress=4, full=None, turn=5, ready=6):
    return dict(offer=offer, again=again or offer, accepted=accepted, refused=refused, progress=progress,
                full=full or progress, turn=turn, ready=ready)


REPEATED = dict(offer=1, again=2, accepted=3, refused=4, progress=5, turn=6, ready=7)
TALK = dict(turn=5, ready=4)
PARCEL = dict(full=5, turn=6, ready=4)
AGAIN_LAST = dict(turn=5, again=6, ready=7)
# Speech numbers, by quest. The client numbers them differently in each family.
SPEECHES = {
    '254-259 266 268 271 272 278-282 288-290 292 293': REPEATED,
    '269': dict(REPEATED, full=8),
    '270': dict(offer=1, again=2, accepted=4, refused=5, progress=6, turn=7, ready=8),
    '261 263 267 274 283 284 89 127': {},
    '260 262': TALK,
    '275 134 719': PARCEL,
    '264': dict(turn=8, ready=10),
    '273': dict(full=5, turn=8, ready=10),
    '285': dict(full=5, turn=9, ready=11),
    '291': dict(turn=8, ready=10),
    '295 297': dict(full=5, turn=6, ready=7),
    '296': dict(accepted=4, refused=5, progress=6, turn=7, ready=8),
    # 38 and 44 have no speech 01. The offer of 45 has two pages, and the second one names the task.
    '38 44 45': dict(REPEATED, offer=2),
    '46': {},
    '90 123': dict(full=5, turn=6, ready=7),
    '124': {},
    '125 126 135': AGAIN_LAST,
    '132': dict(turn=5, ready=6, again=7),
    '133': dict(full=5, turn=13, ready=16),
    '136': TALK,
    '559-573 579-584 590-597': {},
    '603 605 606 718 721 758 785 800': TALK,
    # The key of Mount Roc, and the marks that come with it.
    '91': dict(turn=8, ready=9),
    '92': {},
    '96': dict(full=7),
    '374-376': dict(full=5, turn=6, ready=7),
    # The Pharaoh's Tomb and what follows it.
    '540-544 546-550 574-578 585-589 598-602 644-650 652-658': {},
    '545 551 643 651 659 661 663 665': TALK,
    '660 662 664 666': PARCEL,
    # The Test Arena and the berserk level. The pages at the way in, the traps and the pill are in
    # berserk_quests.rs.
    '346 360': dict(turn=7, ready=9),
    '347 355 361 369': TALK,
    '348 362': dict(turn=5, ready=7),
    '349 363': dict(accepted=3, refused=4, progress=5, full=6, turn=7, ready=9),
    '350 364': dict(full=4, turn=5, ready=6),
    '351 365': dict(refused=10, progress=12, full=11, turn=6, ready=8),
    '352 366': dict(refused=5, progress=3, full=8, turn=6, ready=7),
    '353 359 367 373': PARCEL,
    '354 368': dict(accepted=3, refused=2, full=6, turn=10, ready=12),
    '356 357 370 371': dict(turn=5, ready=8),
    '358 372': dict(refused=5, progress=3, full=6, turn=7, ready=8),
    '413': dict(full=5, turn=6, ready=7),
    '418': dict(full=5, turn=7, ready=8),
    '414': dict(full=5, turn=6, ready=13),
    '416': dict(full=5, turn=11, ready=31),
    '417': dict(turn=6, full=5, ready=9),
    '419': dict(turn=6, full=5, ready=7),
    '815-832 865-882': dict(accepted=2, refused=4, progress=5, turn=8, ready=9),
    '833-853 855-864 883-903 905-914': dict(accepted=2, refused=4, progress=5, turn=7, ready=5),
    '1528-1533 1661-1684': dict(turn=5, ready=6),
    # The Forgotten World. Speech 5 of the daily ones is only a word to whoever comes back too early.
    '720 722 724 727 729 730 732-737 759 761 762 765-769 786-788 801-804': {},
    '723 725 728 760 763': PARCEL,
    '726 731 738 764': dict(turn=5, ready=6, full=7),
    '739-756 770-783 789-798 805-814': dict(turn=6, ready=7),
    # The bets of Mamoje and Soboi. Page 1 of 40 asks a question first, see quest_pages.rs.
    '39': dict(offer=2, again=6, accepted=3, refused=4, progress=5, turn=8, ready=7),
    '40': dict(offer=3, accepted=6, refused=7, progress=8, turn=9, ready=10),
    '41-43 129': {},
    # Roc Mountain.
    '128': dict(full=5, turn=7, ready=8),
    '130': dict(full=5, turn=9, ready=10),
    '131': dict(full=7, turn=8, ready=9),
    '137': dict(refused=9, accepted=3, full=5, turn=14, ready=12),
    '138': dict(turn=11, ready=13),
    '139': dict(turn=9, ready=10),
    # Nine pages lead to the offer, and nothing is said to whoever accepts.
    '140': dict(offer=10, accepted=0, refused=11, progress=12, full=16, turn=13, ready=15),
    '141': dict(accepted=3, refused=4, progress=7, full=27, turn=19, ready=21),
    '142': dict(full=5, turn=10, ready=9),
    '162': dict(full=5, turn=6, ready=9),
    # The trade markets. Who comes back too early hears what is missing, see quest_pages.rs.
    '211-213': dict(progress=6, full=7, turn=12, ready=13),
    # The seeds of the potion merchants. The hearts have no speech for an answer.
    '29': dict(accepted=0, refused=0, progress=2, full=3, turn=4, ready=0),
    '224 398': dict(turn=6, ready=13),
    # The first steps. Raffy has speech 1, Lipria has 2.
    '1116': dict(accepted=3, refused=5, progress=6, turn=7, ready=8),
    '1122': dict(accepted=2, refused=4, progress=5, turn=6, ready=7),
    '1117 1123': dict(turn=5, full=6, ready=8),
    '717 757 784 799': dict(full=5, turn=6, ready=7),
    '377-384': dict(full=5, turn=6, ready=7),
    # The answer to 02 leads to 04, which explains the way to the generals.
    '276': dict(offer=4, accepted=21, refused=5, progress=6, full=7, turn=20, ready=22),
    '277': dict(full=5, turn=7, ready=8),
    '286': dict(full=8, turn=10, ready=11),
    '287': dict(full=5, turn=18, ready=20),
    '294': dict(full=5, turn=18, ready=19),
    # The white viper.
    '265 298': dict(full=9, turn=10, ready=11),
    '299': dict(full=5, turn=6, ready=9),
    '300': dict(turn=21, ready=22),
    '301 302': {},
    '303': dict(full=5, turn=11, ready=13),
    # The scenes with ShinMoo. The pages are in quest_pages.rs, the notices in instance/scene.rs.
    '304': dict(refused=4, progress=15, turn=9, ready=16),
    '305': dict(full=5, turn=9, ready=11),
    '306': dict(full=5, turn=6, ready=7),
    '307': dict(refused=4, progress=5, full=12, turn=11, ready=5),
    '308': dict(offer=8, accepted=18, refused=20, progress=18, turn=9, ready=9),
    '309': dict(refused=16, progress=36, turn=36, ready=15),
    '310': dict(accepted=5, refused=41, progress=40, full=20, turn=19, ready=10),
    '311': dict(full=5, turn=6, ready=16),
    '312': dict(full=5, turn=6, ready=7),
    # Jupiter: the field and the temple.
    '915-1041': {},
    # Arabia: the city, the fields and the two dungeons.
    '1448-1452 1455-1462 1466-1470 1473-1483 1487-1496 1499-1503 1506-1516 1752-1761 1763 1764': {},
    '1453 1454 1463-1465 1471 1472 1484-1486 1497 1498 1504 1505 1762': dict(progress=5, full=4, turn=6, ready=7),
    # The Sky Temple. The talks have no notice of their own, so the reminder is the notice.
    '1781-1790 1793-1796 1798 1799 1802 1803': {},
    '1780 1791 1792 1797': dict(ready=4),
    '1800 1801 1804 1805': dict(full=5, turn=6, ready=4),
}
# The name of an earlier quest in brackets behind the repeat limit. Other
# prerequisites are the links in QuestContentsData.
NAMED = {129: 128, 256: 254, 257: 256, 258: 255, 259: 258, 123: 89, 126: 125, 135: 90}
# The notes of these name the quest before in brackets. The links in QuestContentsData lead forwards
# from the single quests, but backwards from those that repeat.
JUPITER = range(915, 1042)
ARABIA = [*range(1448, 1517), *range(1752, 1765)]
SKY_TEMPLE = range(1780, 1806)
# "Series (Supply Run)", like 963. Only 963 has the link.
# The links to 939 and 942 come from the quests that lead to the same people through the other
# entrance. The players see the notes. 1507 reports what 1506 did, without a link.
NO_LINK = {964, 939, 942, 1507}
# "Hall of Worship Novice" is 946, which has the link. The title of 1448 is "Remose from the Past".
OTHER_TITLE = {920: 946, 1449: 1448}
# Codes in Quest.txt that do not exist. The objectives have the names of these monsters.
MISSPELLED = {'MOB_JUPITER_GUARD': 'MOB_JUPITER_TEMPLE_GUARD', 'MOB_JUPITER_WATCH': 'MOB_JUPITER_TEMPLE_WATCH',
              'MOB_JUPITER_BAAL_MODIFY_ WATCH': 'MOB_JUPITER_BAAL_MODIFY_WATCH',
              'MOB_AR_THIEF_BOSS': 'MOB_ARABIA_THIEF_BOSS', 'MOB_AR_TELBASTA2_ARMOR': 'MOB_AR_TELBASTA_2_ARMOR',
              'MOB_AR_MAD_GENERAL_CLON': 'MOB_ARABIA_MAD_GENERAL_CLONE'}
# Links of QuestContentsData to quests outside of this file.
AFTER = {540: 539}
# Which of several items a quest uses, if it is not each of them in order.
ITEMS = {
    549: ['2'],  # The objective counts Akeru samples. 1 is a Mhont Killer sample.
    550: ['1'],  # The objective counts Devil Worm samples. 2 is a Hyke sample.
    44: [],  # A hunt. Its item is not mentioned anywhere.
    46: ['01'],  # One objective. The other two items have no use in the texts.
    269: ['01'],  # 02 is the reward.
    134: ['01'],  # The speech asks for room for one key.
    128: ['01'],  # 02 and 03 are the reward.
    137: ['01'],  # 02 is the reward.
    142: ['01'],  # 02 is the reward. 03 is the bundle that 141 needs.
    277: ['01'],  # 02 is the reward.
    162: [],  # A hunt. Its item is the reward.
    29: ['02'],  # 01 is the reward.
    310: [],  # The reward.
}
# "Capture": the player brings a living monster. What it takes is in captive_quests.rs.
CAPTURES = {131: 'MOB_QT_01_ANTELOPE_CLON', 265: 'MOB_QT_TQ_THIEF_01', 298: 'MOB_TQ_SNAKEMAN_CLON'}
# Items that work in certain places and fights of a party, see berserk_quests.rs. For each objective
# the item it needs, and how many. The texts have the numbers of 286 and 294, and 287 needs the blood
# of four monsters. The tablets of 276 change together.
PLACES = {140: ([f'{n:02}' for n in range(1, 8)], 1), 418: ([], 1), 141: ([], 1), 276: (['02'], 1), 286: (['02'], 10),
          287: (['02'], 4), 294: ([], 4), 311: (['01'], 1)}
# An item of another quest, or one without a number. 41 asks for the same eyes as 40. 312 delivers the blood of 311,
# of which the client has two items with one name. The second one is not used elsewhere.
BORROWED = {41: ['ITEM_QNO_KT_SMITH_2_01'], 312: ['ITEM_QNO_TQ_BAEKRYEONG_17_02']} | {376 + n: [f'ITEM_QNO_RM_ARCHEMY_{n}'] for n in range(1, 9)}
BORROWED |= {i: [f'ITEM_QNO_AR_{i - 1661:03}'] for i in (1752, 1756, 1761, 1762)}
# The last two deliveries carry the traces of 1803.
BORROWED |= {i: [f'ITEM_QNO_SKYTEMPLE_{min(i - 1779, 24):03}'] for i in range(1798, 1806)}
# The player collects something or waits. The second objective belongs to the waiting.
OR_WAITS = {137}
# The Forgotten World. Quest.txt has no monsters for these quests, so they come from the task text,
# in the words of the client. The levels choose the group in the codes.
FORGOTTEN = {
    'Togui': 'TOGUI_TOGUI', 'Togui Fighter': 'TOGUI_TOGUICRAZY', 'Togui Boomer': 'TOGUI_TOGUIBOOM',
    'Togui Sorcerer': 'TOGUI_TOGUIMAGIC', 'Togui Warrior': 'TOGUI_TOGUISTRONG', 'Togui Soldier': 'TOGUI_TOGUISOLDIER',
    'Togui Doll': 'TOGUI_TOGUIDOLL', 'Togui General': 'TOGUI_TOGUIGENERAL', 'Togui Captain': 'TOGUI_TOGUICAPTAIN',
    'Togui Generals': 'TOGUI_TOGUIGENERAL', 'Togui Captains': 'TOGUI_TOGUICAPTAIN',
    'Togui Elder': 'TOGUI_TOGUIELDER', '\ud1a0\uadc0': 'TOGUI_TOGUI',
    'Flame Salamander': 'FLAME_SALAMANDER', 'Flame Giant': 'FLAME_GIANT', 'Flame Ghost': 'FLAME_GHOST',
    'Flame Archer': 'FLAME_ARCHER', 'Flame Evil': 'FLAME_EVIL', 'Flame Gigante': 'FLAME_GIGANTIC',
    'Flame Master': 'FLAME_CRAZY', 'Flame Witch': 'FLAME_WITCH', 'Flame Captain': 'FLAME_CAPTAIN',
    'Honghaea': 'FLAME_ADJUTANT', 'Flame Cow King': 'FLAME_COWKING',
    'Ghost Marauder': 'GHOST_MARAUDER', 'Seiren': 'GHOST_SEIREN', 'Ghost King Nipper': 'GHOST_KINGNIPPER',
    'Ghost Pirate': 'GHOST_PIRATE', 'Ghost Commander': 'GHOST_COMMANDER', 'Ghost Specter': 'GHOST_SPECTER',
    'Ghost Wreck': 'GHOST_WRECK', 'Ghost Glutton': 'GHOST_GLUTTONY', 'Ghost Beast': 'GHOST_BEAST',
    'Ghost Sereness': 'GHOST_UNDINE', 'Ghost Curse': 'GHOST_CURSE',
}
FORGOTTEN_MAPS = {'Phantom of the Crimson Blood': 'TOGUI', 'Burning Abyss': 'FLAME', 'Green Abyss': 'GHOST',
                  'Sea of Resentment': 'GHOST'}
FORGOTTEN_LEVELS = {'35~50': 'A', '51~60': 'B', '61~70': 'C', '71~80': 'A', '81~90': 'B', '91~100': 'A', '101~110': 'B'}
REWARD_ITEM = {142: 1, 277: 1, 287: 3, 294: 5, 310: 5, 130: 5, 131: 3, 137: 3, 265: 1, 269: 10, 123: 1, 413: 10, 414: 10, 416: 10, 417: 10, 418: 1, 419: 10, 374: 5, 375: 3, 376: 1, 162: 5} | {i: 1 for i in range(377, 385)} | {29: 1, 211: 5, 212: 5, 213: 5, 1117: 2, 1123: 2}
GUILD_MANAGERS = ['NPC_CA_GUILD', 'NPC_EU_GUILD', 'NPC_WC_GUILD', 'NPC_KT_GUILD', 'NPC_SD_M_AREA_GUILD',
                  'NPC_SD_T_AREA_GUILD2', 'NPC_AR_GUILD', 'NPC_CH_GENARAL_SP']
# The quests for the berserk level. The client has no text for their objectives, only one key for
# each, so each needs one thing: an item (by the end of its code) or a victory. The monsters are
# those of the texts and of QuestData, where NpcPos has none of them: the Test Arena, the bell and
# the rituals bring them. The code of some items has WHAN instead of HWAN.
ARENA = {
    346: (None, ['MOB_QT_CH_SOLDIER_01_1']),
    348: ('CH_HWAN_1_3_01', ['MOB_TQ_TOMBSTONEGHOST_CLON2', 'MOB_TQ_TOMBSTONEGHOST_CLON', 'MOB_TQ_TOMBSTONEGHOST']),
    349: ('CH_HWAN_1_3_03', ['MOB_QT_CH_TOMBSTONE_01']),
    351: ('CH_HWAN_1_4_01', []),
    352: ('CH_HWAN_1_5_02', ['MOB_QT_CH_CHARGHOST_01']),
    354: (None, ['MOB_QT_CH_SOLDIER_02_1']),
    356: ('CH_WHAN_2_3_02', []),
    357: ('CH_WHAN_2_4_02', []),
    358: ('CH_HWAN_2_5_02', ['MOB_QT_CH_CHARGHOST_02']),
    360: (None, ['MOB_QT_EU_SOLDIER_01_1']),
    362: ('CH_HWAN_1_3_01', ['MOB_RM_ROCKY']),
    368: (None, ['MOB_QT_EU_SOLDIER_02_1']),
}
ARENA |= {i + 14: ARENA[i] for i in (349, 351, 352, 356, 357, 358)}
# What the giver hands over for the next person.
ARENA_PACKAGES = {350: 'CH_HWAN_1_4_03', 364: 'EU_HWAN_1_4_01', 353: 'CH_HWAN_1_5_02', 367: 'CH_HWAN_1_5_02',
                  359: 'CH_HWAN_2_5_02', 373: 'CH_HWAN_2_5_02'}
ARENA_QUESTS = range(346, 374)
# The European quests 370 to 372 name the Chinese exorcist. Their texts and the quests around them
# mean the witch of Constantinople. 364 and 365 have the key of a name instead of a code.
ARENA_PEOPLE = {'NPC_CH_SHAMAN': 'NPC_EU_WITCH', 'SN_NPC_EU_HUNTER': 'NPC_EU_HUNTER'}
# The quest table does not say who the Slave Watchers of the text are. The Korean name of this
# monster is the same words.
HUNTED = {162: ['MOB_QT_01_WINGTRIBE']}
# The quest table has no monsters for most quests of the temple of Jupiter. The objectives and the
# speeches have their names, in this order. All the statues of 970, both kinds of minotaurs for 975
# and both kinds of demons for 987 are choices of this server: their texts name only the kind.
HUNTED |= {i: ['MOB_JUPITER_' + name for name in names.split()] for i, names in {
    924: 'THE_EARTH1 THE_EARTH2',
    926: 'ANATU_LION ASHERAH_LION',
    927: 'IMMOTAL_PROTECTION IMMOTAL_GUARD IMMOTAL_WATCH',
    928: 'IMMOTAL_GRIFFIN IMMOTAL_GRIFFIN_GUARD IMMOTAL_GRIFFIN_CONQUEROR',
    930: 'YUNO',
    932: 'JUPITER',
    941: 'DARK_DOG DARK_DOG2',
    944: 'BAAL',
    970: 'SOUL_CUTER SOUL_BREAKER SOUL_WATCHER',
    971: 'APOLLO_LION NIKE_LION',
    972: 'SOUL_CUTER SOUL_BREAKER SOUL_WATCHER',
    973: 'GRIFFIN GRIFFIN_GUARD GRIFFIN_IMMOTAL',
    974: 'SOUL_CUTER',
    975: 'MINO DESPAIR_MINO',
    976: 'IMMOTAL_PROTECTION IMMOTAL_GUARD IMMOTAL_WATCH',
    977: 'IMMOTAL_PROTECTION IMMOTAL_GUARD IMMOTAL_WATCH',
    978: 'YUNO',
    979: 'IMMOTAL_GUARD IMMOTAL_WATCH',
    980: 'IMMOTAL_GRIFFIN IMMOTAL_GRIFFIN_GUARD IMMOTAL_GRIFFIN_CONQUEROR',
    981: 'CURSING_FANATICISM ANGER_FANATICISM MEANNESS_FANATICISM',
    982: 'CURSING_FANATICISM ANGER_FANATICISM MEANNESS_FANATICISM',
    983: 'BLOOD_WITCH2 CHARM_WITCH2',
    984: 'VAMPIRE_DEVILDOG VAMPIRE_WATCHDOG',
    985: 'METAMORPHOSIS_CT METAMORPHOSIS_INFECTION',
    986: 'DARK_DOG DARK_DOG2',
    987: 'DEVIL_DARK DEVIL_HELL',
    988: 'NIGHTMARE_SERPENT FEAR_SERPENT',
    989: 'BLOOD_WITCH CHARM_WITCH',
    990: 'METAMORPHOSIS_FANATICISM TRANSFORMATION_FANATICISM',
    991: 'BABILION',
    992: 'NIKE_LION',
    993: 'METAMORPHOSIS_FANATICISM TRANSFORMATION_FANATICISM DESPAIR_FANATICISM',
    994: 'BAAL_DEVILDOG BAAL_WATCHDOG',
    # The quest table has the Gorgon as well. The only objective is about the prophets.
    1032: 'BAAL_CURSING_WATCH_CLONE',
    # The quest table has these in another order than the objectives.
    995: 'TEMPLE_PROTECTION TEMPLE_WATCH TEMPLE_GUARD',
}.items()}
# "Defeat Jupiter" has no number.
ONE_BOSS = (924, 932, 944)
# Any ordinary monster leaves these. How many to collect.
FROM_ANYTHING = {29: 10, 224: 500, 398: 500}
# People on the way: who, items taken, items given, objectives fulfilled, and
# the speeches: greeting, handing over, coming back, full bag, screen notice.
# A quest starts with the items of the first entry and returns those of the last.
ERRANDS = {
    264: ([], [(['NPC_CH_SHAMAN'], [], ['01'], [0], 5, 10, 6, 7, None)], ['01']),
    273: (['01'], [(['NPC_WC_GENARAL_SW'], ['01'], ['02', '03'], [0], 6, 10, 7, 5, None)], ['02', '03']),
    285: (['01'], [(['NPC_CH_POTION'], ['01'], ['02'], [0], 6, 11, 7, 8, None)], ['02']),
    291: ([], [(['NPC_CH_PRIEST'], [], ['01'], [0], 5, 10, 6, 7, None)], ['01']),
    133: (['04'], [(['NPC_RM_SLAVE3'], ['04'], ['03', '01'], [2, 3], 6, 8, 17, 9, 15),
                   (['NPC_RM_SLAVE2'], ['01'], ['02'], [0, 1], 10, 11, 18, 12, None)], ['02', '03']),
    130: (['01'], [(['NPC_RM_YOUNGWOMAN1'], ['01'], [], [0], 7, 10, 8, 5, None)], []),
    138: ([], [(['NPC_KT_MINISTER'], [], [], [0], 5, 9, 10, 4, None)], []),
    # Each of the entertainers has a speech for knowing something and one for knowing nothing.
    303: (['01', '03'], [(['NPC_CH_MOONSHADOW'], ['01', '03'], ['02'], [0], 6, 8, 9, 10, None)], ['02']),
    305: (['01'], [(['NPC_KT_ACCESSORY'], ['01'], ['02', '03'], [0], 6, 6, 7, 8, None)], ['02', '03']),
    300: ([], [(['NPC_CH_KISAENG1'], [], [], [0], 6, 6, 8, 4, None),
               (['NPC_CH_KISAENG2'], [], [], [1], 10, 10, 12, 4, None),
               (['NPC_CH_KISAENG3'], [], [], [2], 14, 14, 14, 4, None),
               (['NPC_CH_KISAENG4'], [], [], [3], 16, 16, 16, 4, None),
               (['NPC_CH_KISAENG5'], [], [], [4], 18, 18, 18, 4, None),
               (['NPC_CH_KISAENG6'], [], [], [5], 20, 20, 20, 4, None)], []),
    416: ([], [(GUILD_MANAGERS, [], [], [0], 8, 31, 31, 8, None)], []),
    # The box, and a hunt besides. The hunt is in ROC.
    211: (['01'], [(['NPC_CH_KISAENG3'], ['01'], ['02'], [0], 9, 9, 10, 11, None)], ['02']),
    212: (['01'], [(['NPC_WC_WAREHOUSE_M'], ['01'], ['02'], [0], 9, 9, 10, 11, None)], ['02']),
    213: (['01'], [(['NPC_KT_SPECIAL'], ['01'], ['02'], [0], 9, 9, 10, 11, None)], ['02']),
    # The Medicine Supplier has no speech of the quest. The two notices stand in for it.
    1117: ([], [(['NPC_LEVEL_SUPPLIES_POTION_EU'], [], [], [0], 7, 8, 8, 6, None)], []),
    1123: ([], [(['NPC_LEVEL_SUPPLIES_POTION_CH'], [], [], [0], 7, 8, 8, 6, None)], []),
    # The slave has one speech for the handover, so the reminder follows it.
    91: ([], [(['NPC_RM_SLAVE1'], [], ['03'], [2], 5, 6, 6, 7, None)], ['03']),
}
# The key of Mount Roc. For each objective the monsters, by the names in the texts, and the amount.
# The texts of 91 and 96 say one of each, those of 92 have the number.
ROC = {
    91: [(['MOB_QT_RM_FEATHERMASK_01'], 1), (['MOB_QT_RM_ROCKY_CLON_01'], 1), ([], 1)],
    92: [(['MOB_RM_WINGTRIBE_CLON', 'MOB_RM_WINGTRIBE'], 5),
         (['MOB_RM_WINGTRIBESPEAR_CLON', 'MOB_RM_WINGTRIBESPEAR'], 7)],
    96: [([f'MOB_QT_{n:02}_ROCKY_CLON2'], 1) for n in range(1, 8)],
    211: [([], 1), (['MOB_CH_WHITETIGER'], 20)],
    212: [([], 1), (['MOB_WC_HYEONGCHEON'], 20)],
    213: [([], 1), (['MOB_TK_EDIMMU_CLON'], 20)],
}
# QuestContentsData lists two objectives of 91, one of 96 and two of 138.
# The client has the texts of all. The last one of 140 is the pile that the seven kinds make.
OBJECTIVES = {91: 3, 96: 7, 138: 1, 140: 7}
# The quest table names these with one more number, and those have no text.
OBJECTIVE_KEYS = {1116: 'SN_CON_TUTORIAL_2011_EU_1', 1117: 'SN_CON_TUTORIAL_2011_EU_2',
                  1122: 'SN_CON_TUTORIAL_2011_CH_1', 1123: 'SN_CON_TUTORIAL_2011_CH_2',
                  # These have a second objective without a text. Their notes do not mention it either.
                  1030: 'SN_CON_QNO_JUPITER_SUB_078_1', 1031: 'SN_CON_QNO_JUPITER_SUB_079_1'}
# "After completing Preparation of material 2, may attempt from Test of Village Chief."
ROUND = [91, 92, 96]
# The first item is the usual reward, the others come on top.
SEVERAL_GIFTS = [96, 128]
# Paid with the marks that quest 96 gives.
MARKS = {374: 'ITEM_QNO_RM_MEETROC_ECT_01', 375: 'ITEM_QNO_RM_MEETROC_ECT_02', 376: 'ITEM_QNO_RM_MEETROC_ECT_03'}
# QuestContentsData names the slave on the way as the receiver of 91. The speeches 08 and 09 belong
# to the chief. The receiver of 307 has a code that does not exist, and the texts of 307 and 308 name
# ShinMoo. The texts of 312 name Sochil, not the herbalist.
RECEIVER = {91: 'NPC_RM_VILLAGECHIEF', 307: 'NPC_CH_QT_FLAMEMASTER', 308: 'NPC_CH_QT_FLAMEMASTER',
            312: 'NPC_CH_BEGGARBOY'}
GIVER = {308: 'NPC_CH_QT_FLAMEMASTER'}
# Somebody who only stands in a copy of a map, see instance/scene.rs.
STAGED = ['NPC_CH_QT_FLAMEMASTER']
# The reward has one ring for each people.
BY_RACE = [311]
# The quest table names the tomb, not the monsters. They are in the texts: the
# objective names the god, and the speeches of 644 to 649 name the monsters.
TOMB_ZONES = {'SN_ZONE_21836_10': '', 'SN_ZONE_21836_11': '_2', 'SN_ZONE_21836_12': '_3'}
GODS = ['SPHINX', 'SEKHMET', 'NEPHTHYS', 'HORUS', 'OSIRIS']
OSTRACONS = [['LLIGHTINGKHEPRI', 'DEMONBUG'], ['MONT', 'KEISAS'], ['HERON'], ['TELBASTA', 'BASTET', 'BAST'],
             ['SAND_HYENA', 'CHIEF_HYENA'], ['MUMMY_RAGE', 'MUMMY_HUBRIS'], GODS]
TOMB_HUNTS = {first + n: [god] for first in (540, 574, 585, 598) for n, god in enumerate(GODS)}
TOMB_HUNTS |= {first + n: names for first in (644, 652) for n, names in enumerate(OSTRACONS)}
# Speech 7 sends everybody away who is not in a party with shared experience and items.
PARTY_ONLY = '540-544 574-578 585-589 598-602'
# "Quest available only when in a party." It has no speech of its own for that: the one that asks
# for allies with shared experience and items is also the answer to whoever accepts.
PARTY_LINES = {i: 7 for i in ids(PARTY_ONLY)} | {96: 2, 128: 6}
# The task text of these two belongs to another level. The name, the level and
# the reward table of the quest agree with each other.
WRONG_BAND = {827: (1, 9), 828: (10, 19)}
# "110~119" in the name, and monsters of the levels 111 to 120. They begin one level above the quest.
ONE_ABOVE = {826, 876}
# The quest table has a code that does not exist. The text sends the player to
# WalYoung in the Wealthy Village, and that is where this NPC stands.
# The other one is misspelled: the texts of 663 to 666 name General Ratchel.
RENAMED = {'NPC_CH_SOLDIER_S01': 'NPC_CH_SOLDIER_SO1', 'NPC_TQ_MOONSHADOW': 'NPC_CH_MOONSHADOW', 'NPC_EU_GENARAL': 'NPC_EU_GENERAL'}
RENAMED |= {f'NPC_AR_FARMER_{n}': f'NPC_AR_FARMER{n}' for n in (1, 2, 3)} | {'NPC_AR_YAMAI': 'NPC_AR_YAMAIN'}
DEEDS = {413: 'AcademyMatching', 414: 'FriendRequest', 417: 'Dismantling', 419: 'AcademyFounding',
         717: 'Collection(1)', 757: 'Collection(2)', 784: 'Collection(3)', 799: 'Collection(4)'}
# 211 to 213 are "Only For Merchants". There is no such job in this version, and the hunters do the trade.
JOB_ONLY = {605: 'Hunter', 606: 'Thief', 211: 'Hunter', 212: 'Hunter', 213: 'Hunter'}
# "Potion Merchants in the Villages", in the words of 29. 224 has their names.
SAME_PEOPLE = {29: 224}
# The texts of 29 are for both races, and the twin for Europeans is not in the quest table.
FOR_EVERYBODY = {29}
# Places that players can reach: the fields, the tomb up to its fourth floor, the temple in Egypt,
# the one of Jupiter and the hideout of Kalia.
OPEN_CAVES = {-32767, -32761, -32762, -32763, -32764, -32752, -32749, -32748, -32747, -32746, -32743}
# Areas in RefRegion.txt that players cannot reach, or only in a copy of their own.
CLOSED_AREAS = ('ARABIA_DUNGEON', 'ARABIA_FIELD_02_BOSS', 'JUPITER_A', 'JUPITER_B')


def load(root):
    files = {p.name.lower(): p for p in root.glob('*') if p.is_file()}

    def rows(name):
        path = files[name.lower().removesuffix('.txt') + '.txt']
        # A row ends with CR LF. A speech can have a plain LF inside.
        return [line.split('\t') for line in path.read_bytes().decode('utf-16').split('\r\n') if line]

    def table(name):
        return [row for (part,) in rows(name) for row in rows(part) if row[0] == '1']

    data = argparse.Namespace()
    data.quests = {int(r[1]): r for r in table('QuestData')}
    data.contents = {r[0]: r for r in rows('QuestContentsData')}
    data.rewards = {int(r[0]): r for r in rows('RefQuestReward')}
    data.gifts = collections.defaultdict(list)
    for row in rows('RefQuestRewardItems'):
        data.gifts[int(row[0])].append(row)
    data.mobs = {r[2]: [MISSPELLED.get(name, name) for name in r[11].split(',')] for r in rows('Quest') if len(r) > 11}
    data.actors = {r[2]: r for r in table('CharacterData')}
    data.items = {r[2]: int(r[1]) for r in table('ItemData')}
    data.names = {r[2]: r[5] for r in table('ItemData')}
    data.texts = {r[2]: r[9] for name in ('textquest_otherstring', 'textquest_queststring', 'textquest_speech&name')
                  for r in table(name) if len(r) >= 10 and r[9] != '0'}
    data.objects = {r[2]: r[9] for r in table('TextData_Object') if len(r) >= 10}
    data.regions = collections.defaultdict(set)
    for row in rows('NpcPos'):
        data.regions[int(row[0])].add(int(row[1]))
    data.closed = {int(row[0]) for row in rows('RefRegion') if row[3].upper().startswith(CLOSED_AREAS)}
    for line in LOCAL_PLACES.read_text().splitlines():
        monster, region, *_ = line.split('\t')
        data.regions[int(monster)].add(int(region))
    return data


def reachable(data, actor):
    return any(region > 0 or region in OPEN_CAVES for region in data.regions[actor])


def plain(text):
    return re.sub(r'\s+', ' ', re.sub(r'<[^>]*>', ' ', text))


def repeats(data, row):
    note = data.texts.get(row[10], '') or re.search(
        '(?:Format|Type|Quest Style) (.*?) \u25c8', plain(data.texts[row[8]]))[1]
    if 'Once per day' in note or 'Restricted to once per day' in plain(data.texts[row[8]]):
        return 'Daily'
    if int(row[1]) in ARENA_QUESTS:
        require(re.search(r'Available (?:1 Time Only|once)', note, re.I), (row[2], note))
        return 'Once'
    if re.search(r'Can be repeat|Repeatable \(unlimited\)|Unlimited Repeatable|Repetition available|Unlimited repeats', note):
        return 'Unlimited'
    if note == 'Not available':
        # Korean: no condition. The task text is right.
        require('Form Unlimited attempts' in plain(data.texts[row[8]]), row[2])
        return 'Unlimited'
    match = re.search(r'(?:Available )?(\d+) [Tt]imes?|Repeatable \(x(?P<more>\d+)\)', note)
    times = match and (match[1] or match['more'])
    if times and int(times) > 1:
        return f'Times({times})'
    require(match or re.search(r'Available Once|One-time [Qq]uest', note), (row[2], note))
    return 'Once'


def before_in_note(data, i, family):
    """The quest that the note names, compared with the link between the two."""
    match = re.search(r'Series \((.*)\)$', data.texts[data.quests[i][10]].strip())
    if not match:
        return []
    def key(name):
        return re.sub(r'\W+', '', name).lower()
    before, = [OTHER_TITLE[i]] if i in OTHER_TITLE else [n for n in family if key(data.texts[data.quests[n][5]]) == key(match[1])]
    codes = data.quests[i][2], data.quests[before][2]
    linked = [data.contents[a][3].split(',') for a in codes]
    require((codes[0] in linked[1] or codes[1] in linked[0]) != (i in NO_LINK), (codes, linked))
    return [before]


def band(data, low, high):
    """Ordinary monsters of these levels that stand where players can go."""
    left_out = re.compile(r'MOB_QT_|EVENT|TREASUREBOX|SNAKETRAP')
    found = [int(r[1]) for r in data.actors.values() if r[2].startswith('MOB_') and not left_out.search(r[2])
             and r[15] == '0' and low <= int(r[57]) <= high and reachable(data, int(r[1])) and not data.regions[int(r[1])] <= data.closed]
    require(found, (low, high))
    return sorted(found)


def rust(values):
    return '&[' + ', '.join(str(v) for v in values) + ']'


def bits(objectives):
    return sum(1 << n for n in objectives)


def tomb_monsters(data, i, zone):
    return [f'MOB_SD_{name}{TOMB_ZONES[zone]}' for name in TOMB_HUNTS[i]]


def forgotten_monsters(data, i):
    """A list of codes for each objective."""
    text = re.search(r'Monsters (.*?) ?\u25c8', plain(data.texts[data.quests[i][8]]).split('NPC', 1)[1])[1]
    level = re.search(r'level (\d+~\d+)', text)[1]
    end = FORGOTTEN_LEVELS[level]
    world, = {short for name, short in FORGOTTEN_MAPS.items() if name in text}
    standing = {code for code, r in data.actors.items() if data.regions[int(r[1])]}

    def codes(name):
        found = sorted(code for code in standing if re.fullmatch(f'MOB_GOD_{name}_{end}[1-4]', code))
        require(found, (i, name, end))
        return found
    if text.startswith('Monsters '):
        require('Except Envy and Treasure Box' in text, (i, text))
        return [[code for code in codes(world + '_[A-Z]+') if not re.search('_ENVY_|_TREASUREBOX_', code)]]
    names = [name.strip() for name in text.split('(')[0].split(',')]
    return [codes(FORGOTTEN[name]) for name in names]


def sky_monsters(data, i):
    """A list of codes for each objective. Quest.txt has none, the task text has the names."""
    text = re.search(r'Monster (.*?) ?\u25c8', plain(data.texts[data.quests[i][8]]), re.S)[1].strip()
    standing = {code: r for code, r in data.actors.items() if re.match('MOB_SKYTEMPLE_[ABC]_', code) and data.regions[int(r[1])]}
    everywhere = {'All monsters in the Shambhala(Ice Temple)': 'A', 'All monsters in the Shambhala(Fire Temple)': 'B',
                  'All monsters in the Temple of Destruction': 'C'}
    if text in everywhere:
        return [sorted(code for code in standing if code.startswith(f'MOB_SKYTEMPLE_{everywhere[text]}_'))]
    found = [[code for code, r in standing.items() if data.objects[r[5]] == name.strip()] for name in text.split(',')]
    require(all(len(codes) == 1 for codes in found), (i, text, found))
    return found


def generate(data):
    speech = {}
    for quests, lines in SPEECHES.items():
        for i in ids(quests):
            require(i not in speech, i)
            speech[i] = speeches(**lines)
    by_code = {row[2]: i for i, row in data.quests.items()}
    previous = collections.defaultdict(list)
    for i in speech:
        for follower in data.contents[data.quests[i][2]][3].split(',') if i not in JUPITER and i not in ARABIA and i not in SKY_TEMPLE else []:
            if by_code.get(follower) in speech:
                previous[by_code[follower]].append(i)
    for i in speech:
        family = next((family for family in (JUPITER, ARABIA, SKY_TEMPLE) if i in family), None)
        if family:
            previous[i] = before_in_note(data, i, family)
            require(set(previous[i]) <= set(speech), (i, previous[i]))
    for i, first in NAMED.items():
        name = data.texts[data.quests[first][5]]
        require(name.lower().rstrip('s') in data.texts[data.quests[i][10]].lower(), (i, name))
        previous[i] = [first]
    for i, before in AFTER.items():
        links = data.contents[data.quests[before][2]][3].split(',')
        require(data.quests[i][2] in links and not previous[i], (i, before))
        previous[i] = [before]
    for i in ids(PARTY_ONLY):
        require('party with Auto EXP/Item Sharing' in data.texts[f'SN_TALK_{data.quests[i][2]}_07'], i)
    order, done = [], set(AFTER.values())
    while len(order) < len(speech):
        ready = [i for i in sorted(speech) if i not in done and set(previous[i]) <= done]
        require(ready, 'circular links')
        order += ready
        done |= set(ready)

    bands, out = {}, []
    daily = collections.defaultdict(list)
    for i in speech:
        if data.quests[i][2].startswith('QSP_DAILY_'):
            daily[data.quests[i][2][:12]].append(i)
    for i in order:
        out += quest(data, i, speech[i], previous[i], bands, daily)
    yield '// Generated by tools/more_quests.py from Media textdata.'
    yield '/// Ordinary monsters by level that stand in the fields and the open caves.'
    for (low, high), name in sorted(bands.items()):
        yield '#[rustfmt::skip]'
        yield f'const {name}: &[(u32, u8)] = &['
        found = band(data, low, high)
        for start in range(0, len(found), 10):
            yield '    ' + ' '.join(f'({m}, 100),' for m in found[start:start + 10])
        yield '];'
    yield '#[rustfmt::skip]'
    yield 'const MORE: &[More] = &['
    yield from out
    yield '];'
    levels = [(i, int(data.rewards[i][16])) for i in sorted(speech) if i in data.rewards and int(data.rewards[i][16])]
    require(set(levels) == {(353, 1), (359, 2), (367, 1), (373, 2), (660, 3), (662, 4), (664, 3), (666, 4)}, levels)
    yield '/// The berserk level after these quests.'
    yield '#[rustfmt::skip]'
    yield f'pub(super) const BERSERK_LEVELS: &[(u32, u8)] = {rust(levels)};'
    yield '/// Items that come on top of the reward of these quests.'
    yield '#[rustfmt::skip]'
    more = [f'({i}, {rust((data.items[r[3]], int(r[7])) for r in data.gifts[i][1:])})' for i in SEVERAL_GIFTS]
    yield f'const MORE_GIFTS: &[(u32, &[(u32, u16)])] = {rust(more)};'
    yield '/// The texts of all objectives, where the quest table has only some.'
    yield '#[rustfmt::skip]'
    more = [f'({i}, {rust(chr(34) + key + chr(34) for key in objective_keys(data, i))})' for i in OBJECTIVES | OBJECTIVE_KEYS]
    yield f'const OBJECTIVES: &[(u32, &[&str])] = {rust(more)};'
    yield '/// These follow each other, and the first one opens again only after the last.'
    yield '#[rustfmt::skip]'
    yield f'const ROUND: &[u32] = {rust(ROUND)};'
    yield '/// Offered only in a party that shares experience and items, and what the others hear.'
    yield '#[rustfmt::skip]'
    yield f'const PARTY_ONLY: &[(u32, u8)] = {rust(PARTY_LINES.items())};'


def objective_keys(data, i):
    code = data.quests[i][2]
    if i in OBJECTIVE_KEYS:
        require(OBJECTIVE_KEYS[i] in data.texts, code)
        return [OBJECTIVE_KEYS[i]]
    if i not in OBJECTIVES:
        return [key for key in data.contents[code][5:13] if key != 'xxx']
    keys = [f'SN_CON_{code}_{n:02}' for n in range(1, OBJECTIVES[i] + 1)]
    require(all(key in data.texts for key in keys)
            and (i == 140 or f'SN_CON_{code}_{len(keys) + 1:02}' not in data.texts), code)
    return keys


def quest(data, i, lines, previous, bands, daily):
    row = data.quests[i]
    code = row[2]
    info = data.contents[code]
    actor = {name: int(r[1]) for name, r in data.actors.items()}
    # One text of 1514 starts with a space.
    texts = [data.texts.get(key, '').lstrip() for key in objective_keys(data, i)]
    require(all(texts) or i in ARENA_QUESTS, (code, 'an objective without text'))
    pay = data.rewards.get(i)
    exp, sp_exp, sp, gold, job_exp = (int(pay[n]) for n in (11, 12, 13, 10, 19)) if pay else (0,) * 5
    if i in ARABIA:
        # The reward table has no rows for these, and the task texts have the numbers. Where the English
        # one says "Skill Exp", the Korean one has the same words as for skill points.
        require(not pay and not data.gifts[i], code)
        found = re.search(r'(?:EXP|Experience) (\d+) / Skill (?:Points|Exp) (\d+) / GOLD (\d+) ', plain(data.texts[row[8]]))
        exp, sp, gold = (int(n) for n in found.groups())
    elif i in SKY_TEMPLE:
        require(not pay and not data.gifts[i], code)
        found = re.search(r'Reward\s*EXP (\d+)(?: / Skill Points (\d+))?(?: / GOLD (\d+))?\s', plain(data.texts[row[8]]))
        exp, sp, gold = (int(n or 0) for n in found.groups())
    prefix = 'ITEM_' + code.replace('BAEKRYOUNG', 'BAEKRYEONG') + '_'
    if code.startswith('QSP_DAILY_'):
        prefix = 'ITEM_' + code[:12] + '_'
    items = {key.removeprefix(prefix): n for key, n in data.items.items() if key.startswith(prefix)}
    chosen = [items[key] for key in ITEMS.get(i, sorted(items))] + [data.items[key] for key in BORROWED.get(i, [])]

    def people(names):
        codes = [n.strip() for n in names.lstrip('(').rstrip(')').split(',')]
        renamed = ARENA_PEOPLE if code.startswith('QNO_EU_HWAN_') else RENAMED
        found = [actor[n] for n in (renamed.get(n, n) for n in codes) if n in actor]
        found = [n for n in found if reachable(data, n) or n in (actor[name] for name in STAGED)]
        require(found, (code, names))
        return found
    if i in SAME_PEOPLE:
        info = info[:-2] + data.contents[data.quests[SAME_PEOPLE[i]][2]][-2:]
    givers, receivers = people(GIVER.get(i, info[-2])), people(RECEIVER.get(i, info[-1]))
    if len(receivers) > 1 and len(givers) == 1:
        # The marker leads back to the giver.
        receivers.sort(key=lambda n: n not in givers)

    limit = repeats(data, row)
    collection, packages, also, visits, returns, reward, select = 'None', [], [], [], [], 'None', []
    job, deed, talk, same_day = 'None', 'None', code, []
    if code.startswith('QSP_DAILY_'):
        talk = code[:12]
        same_day = daily[talk]
        note = plain(data.texts[row[8]])
        sp = int(re.search(r'Skill Points ([\d,]+) \(Reward grows', note)[1].replace(',', ''))
    talk = talk.replace('BAEKRYOUNG', 'BAEKRYEONG').replace('TUTORIAL_2011_', '2011_TUTORIAL_')

    if i in ONE_BOSS:
        texts = [text.replace('Defeat ', 'Defeat 1 ') for text in texts]
    counts = [re.match(r'(\w+) +(\d+) ', text) for text in texts]
    require(any(counts) or not any(text.startswith('Defeat ') for text in texts), (code, texts))
    if i in ARENA_QUESTS:
        require(len(texts) == 1 and not texts[0], code)
        item, names = ARENA.get(i, (None, []))
        sources = [actor[name] for name in names]
        monsters = [(0, 1)]
        if i in ARENA_PACKAGES:
            packages = [data.items['ITEM_QNO_' + ARENA_PACKAGES[i]]]
        elif item:
            # A field monster shows the way to the hunt. The others come when they are called.
            if sources and all(reachable(data, n) for n in sources):
                require(set(names) == set(data.mobs[code]), code)
                monsters = [(sources[0], 1)]
            drops = [(n, 100) for n in sources]
            collection = f'Some(CollectionDefinition {{ items: {rust([data.items["ITEM_QNO_" + item]])}, sources: {rust(drops)} }})'
        else:
            also = [(n, 0) for n in sources]
    elif i in MARKS:
        monsters, deed = [(0, int(counts[0][2]))], f'Some(Deed::Holding({data.items[MARKS[i]]}))'
        require(len(texts) == 1 and counts[0][1] == 'Collect' and 'Proof of Alliance' in texts[0], (code, texts))
    elif i in FROM_ANYTHING:
        require(len(texts) == len(chosen) == 1 and texts[0].startswith('Collect '), (code, texts))
        name = bands.setdefault((1, 110), 'LEVEL_1_TO_110')
        monsters = [(band(data, 1, 110)[0], FROM_ANYTHING[i])]
        collection = f'Some(CollectionDefinition {{ items: {rust(chosen)}, sources: {name} }})'
    elif i in CAPTURES:
        require(len(texts) == 1 and texts[0].startswith('Capture ') and reachable(data, actor[CAPTURES[i]]), (code, texts))
        monsters = [(actor[CAPTURES[i]], 1)]
    elif i in PLACES:
        codes, amount = PLACES[i]
        monsters = [(0, amount)] * len(texts)
        found = [items[key] for key in codes]
        require(len(found) in (0, len(texts)), (code, texts))
        if found:
            collection = f'Some(CollectionDefinition {{ items: {rust(found)}, sources: &[] }})'
    elif i in OR_WAITS:
        require(len(texts) == 2 and counts[0][1] == 'Collect' and texts[1].startswith('Waiting '), (code, texts))
        sources = [actor[name] for name in data.mobs[code]]
        monsters = [(sources[0], int(counts[0][2])), (0, 1)]
        collection = f'Some(CollectionDefinition {{ items: {rust(chosen)}, sources: {rust((n, 100) for n in sources)} }})'
    elif i in ERRANDS or i in ROC:
        hunted = ROC.get(i, [([], 1)] * len(texts))
        first, stops, last = ERRANDS.get(i, ([], [], []))
        packages, returns = [items[k] for k in first], [items[k] for k in last]
        groups = [[actor[name] for name in names] for names, _ in hunted]
        require(len(groups) == len(texts) and all(reachable(data, n) for group in groups for n in group), code)
        monsters = [(group[0] if group else 0, n) for group, (_, n) in zip(groups, hunted)]
        also = [(n, k) for k, group in enumerate(groups) for n in group[1:]]
        for text, (_, n) in zip(texts, hunted):
            require(n == int((re.search(r'(?:collect|Hunt) (\d+) ', text) or [0, 1])[1]), (code, text))
        if i in (91, 92):
            found = [items[f'{n:02}'] for n, group in enumerate(groups, 1) if group]
            drops = [(group[0], 100) for group in groups if group]
            collection = f'Some(CollectionDefinition {{ items: {rust(found)}, sources: {rust(drops)} }})'
        for who, takes, gives, objectives, greeting, given, after, full, notice in stops:
            who = [actor[name] for name in who if name in actor and reachable(data, actor[name])]
            visits.append((who, [items[k] for k in takes], [items[k] for k in gives], bits(objectives),
                           greeting, given, after, full, notice))
        require(sum(v[3] for v in visits) == bits(n for n, group in enumerate(groups) if not group), code)
    elif i in DEEDS:
        monsters, deed = [(0, 1)], f'Some(Deed::{DEEDS[i]})'
        require(len(texts) == 1 and not items, code)
    elif code.startswith('QNO_TRADE_') and '_B_' in code or not any(counts):
        require(len(texts) == 1 and not data.mobs.get(code, ['xxx'])[0].startswith('MOB_'), (code, texts))
        monsters, packages = [(0, 1)], chosen
        require(bool(packages) == texts[0].startswith(('Deliver ', 'Delivering ')) or i == 262, (code, texts))
    else:
        require(all(counts), (code, texts))
        amounts = [int(m[2]) for m in counts]
        require({m[1] for m in counts} <= {'Hunt', 'Hunting', 'Defeat', 'Collect', 'Collecting', 'Gathering', 'Make', 'Find'} and all(0 < n <= 1000 for n in amounts), code)
        forgotten = code.startswith(('QNO_FW_', 'QNO_SKYTEMPLE_'))
        level = not forgotten and re.search(r'Monsters? (?:Lv|level) ?(\d+) ?[-~] ?(\d+)', plain(data.texts.get(row[8], '')))
        if level:
            low, high = int(level[1]), int(level[2])
            if i in WRONG_BAND:
                low, high = WRONG_BAND[i]
            require(low <= int(row[3]) + (i in ONE_ABOVE) <= high, (code, low, high))
            name = bands.setdefault((low, high), f'LEVEL_{low}_TO_{high}')
            require(len(chosen) == len(amounts) == 1, (code, chosen))
            monsters = [(band(data, low, high)[0], amounts[0])]
            collection = f'Some(CollectionDefinition {{ items: {rust(chosen)}, sources: {name} }})'
        elif forgotten:
            groups = [[actor[name] for name in names] for names in (sky_monsters if i in SKY_TEMPLE else forgotten_monsters)(data, i)]
            require(len(groups) == len(amounts), (code, groups))
            monsters = [(group[0], n) for group, n in zip(groups, amounts)]
            if counts[0][1] == 'Collect':
                require(len(chosen) == 1, (code, chosen))
                drops = [(n, 100) for n in groups[0]]
                collection = f'Some(CollectionDefinition {{ items: {rust(chosen)}, sources: {rust(drops)} }})'
            else:
                require(not chosen, (code, chosen))
                also = [(n, k) for k, group in enumerate(groups) for n in group[1:]]
        else:
            names = tomb_monsters(data, i, *data.mobs[code]) if i in TOMB_HUNTS else HUNTED.get(i) or data.mobs[code]
            sources = [actor[name] for name in names]
            require(all(reachable(data, n) for n in sources), code)
            if counts[0][1].startswith(('Collect', 'Gathering', 'Make', 'Find')):
                require(len(chosen) == len(amounts), (code, chosen, texts))
                # One monster has every item, several have the same one, or each has its own.
                if len(chosen) > 1 and len(sources) != len(chosen):
                    require(len(sources) == 1, (code, sources))
                    sources *= len(chosen)
                monsters = list(zip(sources, amounts))
                drops = [(n, 100) for n in sources]
                collection = f'Some(CollectionDefinition {{ items: {rust(chosen)}, sources: {rust(drops)} }})'
            else:
                require(not chosen or i == 123, (code, chosen))
                require(len(sources) == len(amounts) or len(amounts) == 1, code)
                monsters = list(zip(sources, amounts))
                also = [(n, 0) for n in sources[len(amounts):]]

    if i in REWARD_ITEM:
        ((*_, item, _, _, _, amount, _, _, _),) = [r[:2] + r[3:] for r in data.gifts[i]]
        require(int(amount) == REWARD_ITEM[i], (code, amount))
        reward = f'Some(({data.items[item]}, {amount}))'
    elif i in SEVERAL_GIFTS:
        require(all(r[4] == 'xxx' for r in data.gifts[i]), (code, data.gifts[i]))
        reward = f'Some(({data.items[data.gifts[i][0][3]]}, {data.gifts[i][0][7]}))'
    elif i in BY_RACE:
        require(all(r[7] == '1' and r[4] == 'xxx' for r in data.gifts[i]), (code, data.gifts[i]))
        select = [(data.items[r[3]], f'"{data.names[r[3]]}"') for r in data.gifts[i]]
    elif code.startswith('QNO_FW_') and data.gifts[i]:
        # "Select 1". Every item of the list has the amount 1.
        note = plain(data.texts[row[8]])
        require('Select 1 ' in note and all(r[7] == '1' and r[4] == 'xxx' for r in data.gifts[i]), (code, data.gifts[i]))
        select = [(data.items[r[3]], f'"{data.names[r[3]]}"') for r in data.gifts[i]]
    elif '_A_' not in code:
        # Those for seeds and fruits are skill points by the number, see quest_pages.rs.
        require(not data.gifts[i] or i in FROM_ANYTHING, code)

    if code.startswith('QNO_TRADE_') and i not in JOB_ONLY:
        side = 'Hunter' if '_HUNTER_' in code else 'Thief'
        part = 'None'
        note = plain(data.texts[row[8]])
        if '_A_' in code:
            each = int(re.search(r'([\d,]+) Job EXP / item \(10% bonus', note)[1].replace(',', ''))
            # The texts of 827 and 828 name another amount. The reward table is right.
            require(each == int(data.gifts[i][0][7]) or i in WRONG_BAND, (code, each))
            each = int(data.gifts[i][0][7])
            require(job_exp * 10 == each * monsters[0][1] * 11, (code, job_exp, each))
            part = f'Some((7, {each}))'
        job = (f'Some(JobTerms {{ side: JobType::{side}, outfit: true, transport: {str("_B_" in code).lower()}, '
               f'modes: true, unfit: 6, danger: 3, exp: {job_exp}, part: {part} }})')
        require('-50% in Safe Mode' in note and exp == sp == 0, code)
    else:
        require(job_exp == 0, code)
        if i in JOB_ONLY:
            job = (f'Some(JobTerms {{ side: JobType::{JOB_ONLY[i]}, outfit: false, transport: false, modes: false, '
                   'unfit: 0, danger: 0, exp: 0, part: None })')

    def line(number):
        """0 stands for a speech without English text."""
        return number if number and f'SN_TALK_{talk}_{number:02}' in data.texts else 0
    said = {name: line(number) for name, number in lines.items()}
    require(said['offer'] and said['again'] and said['turn'], (code, 'no text for the offer or the reward'))
    require(said['ready'] or said['progress'] or i in (416,), (code, 'no text to go by'))
    race = 'None' if i in FOR_EVERYBODY else RACES[info[2]]
    yield '    More {'
    yield '        rule: HuntDefinition {'
    yield f'            id: {i}, code: "{code}", race: {race}, previous: {rust(previous)},'
    yield (f'            giver: {givers[0]}, turn_in: {receivers[0]}, turn_in_line: {said["turn"]}, '
           f'ready_line: {said["ready"]},')
    yield f'            monsters: {rust(monsters)}, collection: {collection},'
    yield f'            packages: {rust(packages)}, exp: {exp}, sp: {sp}, item_reward: {reward},'
    yield '        },'
    yield (f'        talk: "{talk}", lines: Lines {{ offer: {said["offer"]}, again: {said["again"]}, '
           f'accepted: {said["accepted"]}, refused: {said["refused"]}, progress: {said["progress"]}, '
           f'full: {said["full"]} }},')
    yield (f'        limit: QuestLimit::{limit}, same_day: {rust(same_day)}, givers: {rust(givers)}, '
           f'receivers: {rust(receivers)},')
    yield f'        sp_exp: {sp_exp}, gold: {gold}, also: {rust(also)}, returns: {rust(returns)},'
    yield '        visits: &['
    for who, takes, gives, objectives, greeting, given, after, full, notice in visits:
        shown = f'Some({line(notice)})' if notice else 'None'
        yield (f'            Visit {{ npcs: {rust(who)}, takes: {rust(takes)}, gives: {rust(gives)}, done: {objectives}, '
               f'speech: {line(greeting)}, given: {line(given)}, after: {line(after)}, full: {line(full)}, '
               f'notice: {shown} }},')
    yield '        ],'
    chosen = '&[' + ', '.join(f'({n}, {name})' for n, name in select) + ']'
    yield f'        job: {job}, deed: {deed}, select: {chosen},'
    yield '    },'


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('textdata', type=Path)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    result = ('\n'.join(generate(load(args.textdata))) + '\n').encode()
    if args.check:
        require(OUTPUT.read_bytes() == result, 'stale output')
    else:
        OUTPUT.write_bytes(result)
    print('Checked', result.count(b'    More {'), 'further quests')
