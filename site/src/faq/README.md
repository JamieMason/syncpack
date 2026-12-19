# Writing an FAQ

Each `.mdx` file in this folder is one question. Set `title` to the question a user would search for, and `topic` to `versions`, `banned` or `package-json`.

Write, in this order:

1. A short answer.
2. The config, as JSON without comments, so it can be pasted into `.syncpackrc.json`.
3. The command to run.
4. Before and after.
5. Limits, with a caution wherever `fix` deletes an entry.
6. Related links.

Do not add headings: every answer also appears on the `/faq/` page. Run each example against a small project before publishing it.
