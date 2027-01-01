# X poster

Posts as @OrienNetwork by itself, four times a day, with nobody approving
anything. It runs on the founder's always-on desktop
computer (`orien-x.service`). Claude Code there writes and checks the posts
on the founder's own plan, and the pictures use space photos we already have
(`backgrounds.txt`), so only X's own fee is paid. How it works
and its commands are at the top of `orien_x.py`; what it may say, and when a
post is thrown away, is in `rules.py`. `deploy.sh` installs it.

Change the times or the mix in `SLOTS`, the voice in `rules.WRITER`, and the
words that never go out in `rules.BANNED`, then run `deploy.sh` again.
