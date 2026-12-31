# The order of Andalus Center

The one table is `apps/andalus-center/src/order.rs`: the places of the rail and the parts of each.

**The rule: a thing lives with what it is about, never with what one does to it.** Ten places: Home,
Apps, Appearance, Devices, Network & phone, Games, Computer, Updates & undo, Help, Andalus settings.
"Tweaks", "Troubleshooting" and "Performance" named what one does; a Bluetooth problem had three
right places. Each setting has one home; everywhere else there are links.

When it is not clear where something belongs:

1. Looked at, heard or touched: Devices. Inside the case: Computer.
2. Only for games: Games. Helps everything: Computer.
3. Changes how it looks: Appearance, also when a script does it. Changes what keys do: Keyboard.
4. Belongs to one program: Apps.
5. Still two answers: where Windows has it. The other place gets a link.

A new setting goes into the `tweaks` list of a part; a test fails when one has no part, or two.
Settings the look's cards already set one by one are in `FOLDED`: no card of their own.

Pages keep their old names, so old links arrive (`order::lead`, with a test). The strip under the
search shows the parts; "Something wrong?" at its end leads to the repairs of the open part; a link to
another page leaves a way back (Esc). Help has a map of everything, made from the same table.

The language of the PC stands in Andalus settings, beside that of this app: the two are easily taken for one,
and side by side each can say that the other stays. The search finds both.

## How it was tried

60 wishes in everyday words ("My screen goes dark too fast while I am reading"), no word of the app in
them. For each order two language models of different size played people who come from Windows, saw only the names in the
rail and said where they would press first and second. They are no people: this compares orders, it
does not say how many people find something.

| Order | first press right | first or second |
|---|---|---|
| before (54 wishes that had a place) | 50 and 55 % | 59 and 72 % |
| by thing, Fixes apart | 38 and 61 % | 73 and 90 % |
| the same with "Appearance" and "Updates & undo" | 66 and 68 % | 81 and 91 % |
| **this one: repairs with their thing, too** | **85 and 90 %** | **96 and 98 %** |

(In the last row a repair counts as found at its thing or under Help: it is in both.) "Settings" drew
many wrong presses, hence "Andalus settings".
