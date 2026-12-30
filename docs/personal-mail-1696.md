# Personal mail on 1.696

The local agent handles text messages in both clients. Apply all migrations up to `20261230130000_academy_honor.sql`, which allows alliance mail, to the character database before starting the agent. The Rust UI is under Community > Mail. A second click confirms deletion. Open messages are marked read on the server. The original client can submit an empty subject.

## Evidence

The local 32-bit sro_client.exe had SHA-256 52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34. Addresses below are virtual addresses for that build. REA identified the file. Focused Ghidra decompilation and instruction inspection established the following layouts. Tests use constructed byte sequences.

* 0xDF4C61 registers 0xB0DE at 0xDFE7C0. The reply starts with result and command bytes. Failure has a 16-bit error.
* 0xDF4CC0 registers 0x38DD at 0xDFF510. A 1 byte precedes a new header read at 0x708D80. The client displays UIIT_MSG_NEW_POST_GET.
* 0xED8530 checks for a name and message. 0xD42EE0 writes personal mail. 0xD3B490 writes a UTF-16 string with a 16-bit code unit count. 0x876020 writes a narrow name. 0xD44E20 uses other kinds for group sends.
* 0x708A10 reads each header. 0x713E30 reads a message and sets bit 0 in its flags. 0xEDE690 paginates six rows in the original UI. 0xEDDA50 interprets a reserved localization prefix, so personal mail cannot use that prefix.

| 0x70DE command | Request after command | Success after result and command |
| --- | --- | --- |
| 1 | empty | state byte, 16-bit count |
| 2 | 64-bit ID | ID, wide text, byte count, ItemContentData entries without a rent prefix |
| 3 | kind, wide subject, wide body, byte count, narrow names | kind, success count, rejected list |
| 4 | byte count, IDs | byte count, ID and 16-bit result pairs, extra header list |
| 5 | empty | 16-bit total, byte flag, byte count, headers |
| 6 | 16-bit count, IDs | 16-bit total, 16-bit count, ID and presence byte pairs |

Local choices include a 100-message inbox (the window says "Msg: 0 / 100"), 40 UTF-16 units for subjects and 512 for bodies. One account can have at most 10 undeleted messages in an inbox (rejected like a full inbox) and can send a burst of five, then one every ten seconds. Subjects and names cannot contain line breaks. Requests are served in turn per player. Mail stays for 30 days or until it is deleted. A letter with an item that nobody took stays longer, and its 30 days start over whenever the list is opened. Unread indicator behavior and error text still require live official-client verification.

## Dates

Both dates of a header are packed like the server time in `3013`: year since 2000 in 6 bits, month 4, day 5, hour 5, minute 6, second 6, from the lowest bit up. The client writes "No time limit" on a letter of kind 2 and shows the days left on the others (`00EDB6D0`), so guild letters are never removed for their age. Read from the client: `00EDC8DA` to `00EDC973` take the end apart and count days, hours and minutes from now. Three days or less are red (`00EDCD20`), and a past date reads "0 Minutes". `00EDCDD9` reads the hour of the arrival. The end is 30 days after the letter was sent, an owner decision of 26 December. Old letters are removed when the player opens the inbox or somebody writes to it.

## The list

The byte after the total in the list (`more` in the code) is the number of guild letters. The window shows it as "Msg: 0 / 100" (`00EDEA8B`), and each new or deleted letter of kind 2 changes it by one.

The client adds every header it receives to its box, also the one in `38DD`. It asks for the list only while it holds fewer letters than the total says (`00EDD90B`, `00ED7EFD`), so the answer must leave out what it already got. A letter that came before the box was first opened used to appear twice. The box is emptied at logout, and the client starts each visit with command 1. A client that never sends command 1 gets the whole list each time.

## Guild mail

In Community > Mail, choose Guild mail and enter comma-separated character names. The agent accepts kind 2 for named members of the sender's guild. It normalizes duplicate names and checks current membership in the same transaction as delivery. It does not implicitly broadcast. The Rust input currently holds 56 UTF-16 units for guild names combined. Failed recipients remain in the draft after partial success. The guild needs level 3 (`SRO_GGW_GDG_PAPER`), otherwise the letter is refused with the general code. This rule is off while `guild-extras` is off, because no guild can rise then.

## Alliance mail

Kind 3 is "union" in the client. `00ED8530` picks the kind from the open tab and `00D44E20` writes it like guild mail. The client sends it only from a guild of level 4 (`00ED9DDC` to `00ED9EA2`). Its list of recipients (`00EFC1E0`, type 2) holds the masters of the allied guilds. `SRO_GGW_GDG_PAPER` says that any guild member may write such a letter.

The server checks all of this again in the transaction that stores the letter: the guild has level 4, and each recipient is the master of another guild in the same alliance at that moment. Everybody else is reported as failed. The list of the client can also name the master of the own guild, because the alliance contains the own guild. This name is skipped without an error. If nobody is left, the letter is refused. Masters who are offline find the letter at their next login. The limits for text, inbox, sender and rate are those of all letters. While `guild-extras` is off there are no alliances, so the server refuses the kind.

Tried with the official client on 30 December: two masters form a union, one writes, and the other gets the notice and the letter. Writing as an ordinary member and reading after a login are still to try.

## Server-issued items

1.696 writes 0x70DF at 0xED9FF0 with a byte count and one or more 64-bit mail IDs. 0xDFE570 reads 0xB0DF with a success byte and a byte count of (ID, 32-bit field) pairs. 0x713FD0 sets opened and claimed flags and updates the same field as the second time value in the header. It is the end of the letter (see Dates). 0x713E30 uses 0x1062340 for message items. The header lists only reference IDs.

Each server-issued post can carry one stack of an eligible consumable or one plain equipment item via item_ref and quantity. No item fields are trusted from the text composer. There is no player item sending, currency or enhanced equipment. Claims require one free bag slot per post. Database reservation, bag insertion and claim marking share one transaction. The client asks before it deletes letters with an item that nobody took, and leaves them out unless the player ticks that option (`00ED8E67`). So the server deletes every letter it is asked to. The Rust client claims one open post at a time. The agent also accepts batched IDs for the official client.


## Checks

* Run cargo test -p silkroad-protocol --features v657 --test personal_mail for wire fixtures.
* With DATABASE_URL set, run cargo test -p silkroad-agent personal_mail_is_private -- --ignored for isolated temporary tables and rollback.
* Run the local Rust client with --mail-check to log in as SilkyTest, request counts and headers, then log out without opening or changing mail.

* Run cargo test -p silkroad-agent mail -- --ignored with DATABASE_URL set for the temporary-table claim and guild membership checks.
* The official-client send, claim, inventory notification ordering and guild-specific error messages still require in-game confirmation.
