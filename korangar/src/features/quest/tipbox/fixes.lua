-- Corrections of the shipped tipbox_EN.lub pages that leave a tag open. Only the missing characters are listed; they
-- are inserted into the player's own page.
-- USER RULING 2026-10-13 (w3-r17-quest D32): the shipped pages below crash the original
-- exe (0xA915F0 -> 0xA91CD6 -> 0x49F600 for an open tag, 0xA90EC0 for an open INFO).
-- They are fixed in the DATA (each tag closed where the text clearly intends it); the
-- tag parser stays exe-faithful.
-- FixPage(tip id, page number (1-based), page length, position, insert): length and position count the bytes of the
-- loaded page (a line break is one byte). A page of another length is left as it is.

-- 4331: the last <ITEM> of the Level 2 list lost the '>' of its close tag
FixPage(4331, 1, 639, 541, ">")
-- 7084: the Sunken Tower <TIPBOX> link lost its close tag (the INFO is closed, the link text is not)
FixPage(7084, 1, 1164, 1054, "></TIPBOX")
-- 7136: the first <NAVI> link lost the '>' of its close tag
FixPage(7136, 1, 1094, 585, ">")
-- 9077: the INFO of the Elemental Potion Creation link lost the '<' of its close tag
FixPage(9077, 1, 575, 510, "<")
