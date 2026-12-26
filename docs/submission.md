# DoraHacks submission

**Name:** Headstart

**One line:** Prepaid passes where the shop gets cash today and the customer still gets their money back if it closes.

## Description

People pay up front for classes, gyms and coaching, and lose the money when the place shuts. Locking the money in a contract protects them, but shops sell passes because they need cash now, so they have a good reason to say no.

Headstart adds a funder. The customer's money stays locked in a Stellar contract. The funder gives the shop cash today and is repaid, with a fee, as classes happen. If the shop closes, the funder takes the loss and the customer gets every unused class back.

Two rules hold whatever the shop does:

1. Money for unused classes can only go back to the customer. If the shop closes or goes silent, anyone can send it home.
2. The funder can never be down more than the limit they set, even if every customer is the shop in disguise.

**Try it:** https://harshshukla9.github.io/headstart/

The demo runs on Stellar testnet with no wallet and no sign-up. Play the customer, the shop, the funder and a stranger, then try to cheat.

**How we checked it:** 16 scenario tests, 7,200 random steps with every balance compared after each one, and three full stories on testnet with public transactions.

**Status:** testnet only, not audited. Built with the help of Claude Code.

**Code:** https://github.com/harshshukla9/headstart

**Contract:** `CCCEO4PPMLDDXBSZ5Z6TUDDHHDQ4AAH6ETVXGUUTXTVFZNQMV7JL2TSU`

## Two-minute video

Record the demo page. Cut the waits while transactions go through.

| Time | Show | Say |
|---|---|---|
| 0:00 | Top of the page | "You pay for ten classes. After three, the place shuts. Your money is gone." |
| 0:12 | Same | "You could lock the money in a contract. But the shop sold you that pass because rent is due today. So shops say no." |
| 0:25 | Funder offers, customer buys | "Headstart adds a funder. I pay a hundred dollars, and it stays locked." |
| 0:42 | Shop takes $60 | "The shop still gets sixty dollars today, from the funder. My hundred hasn't moved." |
| 0:55 | Three classes | "Each class I take pays the funder back first." |
| 1:08 | "Shop: take another $1" | "The shop tries to take more. The contract refuses: the funder set a limit." |
| 1:20 | Close the shop, stranger sends money home | "Now the shop closes. I don't have to do anything. A complete stranger can send my seventy dollars home, and only to me." |
| 1:38 | Balances | "I paid for three classes and took three. The funder lost thirty dollars, a risk they chose." |
| 1:50 | A transaction on the explorer | "This is all live on Stellar testnet. Try it, and try to cheat." |
