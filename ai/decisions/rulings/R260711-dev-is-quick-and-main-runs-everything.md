+++
date = "2026-07-11"
topics = ["tests", "governance"]
how = "typed"
said = ["A push to main does the whole god damn thing — a test build of the live cloud server and infrastructure. A push to dev does reasonably sane CI checks. Audit all pre-commit hooks for sanity and effectiveness. Dev = fast iteration, main = the real deal."]
where = "project/programs/15-the-gauntlet.md, line 15; once the file is gone, read it in commit 0a079d3df"
+++
# Dev is quick, and main runs everything

A change to `dev` gets sane checks. A change to `main` gets all of them.

## Claude's reading

There is no cloud server any more. What stays is the split: the long tests run at night and before a release.
