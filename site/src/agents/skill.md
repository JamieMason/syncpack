---
name: syncpack
description: Configures and runs syncpack, a command-line tool which keeps dependency versions consistent across the package.json files of a JavaScript monorepo. Use when a project has a .syncpackrc file or syncpack in its devDependencies, when the user mentions syncpack, or when they want to find, fix or prevent mismatched dependency versions.
---

# Keep dependency versions in step with syncpack

Install it in `devDependencies`, so everyone runs the same version:
`npm install syncpack --save-dev`. To try it without installing, use
`npx syncpack`. Run every command from the root of the monorepo. Syncpack
finds the package.json files from the package manager's workspace config.

## Commands

| Command | What it does |
| --- | --- |
| `syncpack lint` | Reports mismatches without changing files. Exits 1 if it finds any, so use it in CI. |
| `syncpack fix` | Writes the fixes which `lint` reports. Add `--dry-run` to preview them. |
| `syncpack update` | Finds newer versions in the registry. `--check` only reports them. `--target patch`, `minor` or `latest` limits them. |
| `syncpack format` | Sorts and formats package.json files. Use `format --check` in CI. |
| `syncpack list` | Lists every dependency and its versions. `--sort count` shows the most used first. |
| `syncpack json` | Prints the same data as JSON, for scripts and `jq`. |

After `fix` or `update`, run the package manager (`npm install`,
`pnpm install`) so the lockfile matches.

Every command but `format` takes the same filters: `--dependencies`,
`--dependency-types` and `--specifier-types`. Quote glob patterns, so the
shell leaves them alone.

```bash
syncpack lint --dependencies 'react'
syncpack fix --dependencies '@types/**' --dependency-types dev
syncpack list --specifier-types exact
```

`syncpack <command> --help` shows every option with examples.

## Configure it in .syncpackrc

Put `.syncpackrc` (JSON) in the root of the monorepo. It can also be YAML,
JavaScript or TypeScript. Most projects only need `versionGroups`.

Syncpack checks each dependency against the version groups in order, and
the first group which matches it wins. Put specific groups before general
ones. A dependency which matches no group joins a default Highest Semver
group, where the highest version wins.

```json
{
  "versionGroups": [
    {
      "label": "Use workspace:* for packages developed in this monorepo",
      "dependencies": ["$LOCAL"],
      "dependencyTypes": ["dev", "prod"],
      "pinVersion": "workspace:*"
    },
    {
      "label": "Use date-fns instead of moment",
      "dependencies": ["moment"],
      "isBanned": true
    }
  ]
}
```

`$LOCAL` matches every package developed in the monorepo. A group with no
`dependencies`, `dependencyTypes`, `packages` or `specifierTypes` matches
every instance but [scoped overrides](/status/is-scoped-override/), such as
`qar@1>zoo`. Only a `dependencies` pattern which matches a scoped override's
key, such as `**>zoo`, puts it in a group. Otherwise it stays in the default
group, where syncpack reports it as valid and leaves it unchanged.

Choose a kind of version group with one property:

| Property | Kind | Rule |
| --- | --- | --- |
| none | Highest Semver | Every instance uses the highest version found |
| `"preferVersion": "lowestSemver"` | Lowest Semver | Every instance uses the lowest version found |
| `"pinVersion": "18.14.2"` | Pinned | Every instance uses this version |
| `"snapTo": ["mobile-app"]` | Snapped To | Every instance uses the version in these packages |
| `"policy": "sameRange"` | Same Range | Every range must overlap the others |
| `"policy": "sameMinor"` | Same Minor | Every version shares one major and minor |
| `"policy": "semverRangeOnly"` | Range Only | Every instance uses the range prefix its semver group requires, and versions may differ |
| `"policy": "catalog"` | Catalog | The version lives in a pnpm, Bun or Yarn catalog, and instances use the `catalog:` protocol |
| `"isBanned": true` | Banned | The dependency must not be used |
| `"isIgnored": true` | Ignored | Syncpack leaves the dependency alone |

`semverGroups` choose the range of each version, such as `"range": "~"`, or
`"range": ""` for exact versions.

## Adopt it step by step

Start with one group for the dependencies you care about, and end with a
group which ignores everything else. It has no `dependencies`, so scoped
overrides stay in the default group, which leaves them unchanged. Widen the
first group over time.

```json
{
  "versionGroups": [
    {
      "label": "Keep react in step",
      "dependencies": ["react", "react-dom"],
      "dependencyTypes": ["dev", "prod"]
    },
    {
      "label": "Ignore everything else for now",
      "isIgnored": true
    }
  ]
}
```

Peer dependencies often use broad ranges such as `>=6.0.0 <9.0.0`, which
differ from the exact versions in `devDependencies`. Put them in their own
group, for example with `"dependencyTypes": ["peer"]` and
`"isIgnored": true`, rather than letting `fix` change them.

## Read a status code

`lint` and `list` show a status code beside each problem, such as
`DiffersToPin`. Each has a page which says when it happens and what `fix`
does: read the [status codes](/status/) page, or search the docs. Fixable
codes are fixed by `fix`. Unfixable and Conflict codes need a change to the
config or to package.json, because syncpack has no fix to apply.

## Read the docs

Every page has a Markdown copy: replace the last `/` of its address with
`.md`, so `/command/fix/` becomes `/command/fix.md`. The home page's copy is
[/index.md](/index.md). [llms.txt](/llms.txt) lists every page.
