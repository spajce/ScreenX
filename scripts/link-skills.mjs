#!/usr/bin/env node
/**
 * Exposes the repo's own skills at the path agent runtimes discover:
 *
 *   .skills/            (source of truth, committed)
 *   .agents/skills  ->  ../.skills   (symlink, committed on POSIX)
 *
 * Usage:
 *   node scripts/link-skills.mjs           # create the link if missing, validate skills
 *   node scripts/link-skills.mjs --force   # replace an existing link/mislink
 *   node scripts/link-skills.mjs --check   # validate only; non-zero exit if the link is wrong
 *
 * Validation runs in CI so a malformed SKILL.md fails the build instead of silently
 * disappearing from an agent's catalog.
 */
import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, readlinkSync, rmSync, symlinkSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const source = join(root, ".skills");
const linkDir = join(root, ".agents");
const link = join(linkDir, "skills");
const args = new Set(process.argv.slice(2));
const checkOnly = args.has("--check");
const force = args.has("--force") || checkOnly;

/** @param {string} file */
function readFrontmatter(file) {
  const text = readFileSync(file, "utf8");
  if (!text.startsWith("---\n")) return null;
  const end = text.indexOf("\n---", 4);
  if (end === -1) return null;
  const block = text.slice(4, end);
  /** @type {Record<string, string>} */
  const fields = {};
  for (const line of block.split("\n")) {
    const match = /^([a-zA-Z_][\w-]*):\s*(.*)$/.exec(line);
    if (!match) continue;
    fields[match[1]] = match[2].replace(/^["']|["']$/g, "").trim();
  }
  return fields;
}

function validateSkills() {
  if (!existsSync(source)) {
    console.error(`✗ missing skill directory: ${relative(root, source)}`);
    return 1;
  }
  const dirs = readdirSync(source, { withFileTypes: true }).filter((d) => d.isDirectory());
  let failures = 0;

  for (const dir of dirs) {
    const file = join(source, dir.name, "SKILL.md");
    if (!existsSync(file)) {
      console.error(`✗ ${dir.name}: missing SKILL.md`);
      failures++;
      continue;
    }
    const fields = readFrontmatter(file);
    if (!fields) {
      console.error(`✗ ${dir.name}: SKILL.md must start with a --- frontmatter block`);
      failures++;
      continue;
    }
    if (fields.name !== dir.name) {
      console.error(`✗ ${dir.name}: frontmatter name "${fields.name ?? ""}" must equal the directory name`);
      failures++;
    }
    if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(dir.name) || dir.name.length > 64) {
      console.error(`✗ ${dir.name}: name must be kebab-case, <= 64 chars`);
      failures++;
    }
    if (!fields.description || fields.description.length < 20 || fields.description.length > 1024) {
      console.error(`✗ ${dir.name}: description must be 20-1024 chars so it can be discovered`);
      failures++;
    }
  }

  console.log(`✓ ${dirs.length} skill(s) validated`);
  return failures === 0 ? 0 : 1;
}

function linkState() {
  if (!existsSync(link) && !isBrokenLink(link)) return "missing";
  try {
    if (!lstatSync(link).isSymbolicLink()) return "not-a-link";
    const target = readlinkSync(link).replace(/\\/g, "/");
    return target === "../.skills" ? "ok" : "wrong-target:" + target;
  } catch {
    return "unreadable";
  }
}

function isBrokenLink(path) {
  try {
    return lstatSync(path).isSymbolicLink();
  } catch {
    return false;
  }
}

function main() {
  const skillCode = validateSkills();
  if (checkOnly) {
    const state = linkState();
    if (state !== "ok") {
      console.error(`✗ ${relative(root, link)}: ${state} (expected symlink to ../.skills)`);
      return 1;
    }
    return skillCode;
  }

  if (!existsSync(linkDir)) mkdirSync(linkDir, { recursive: true });
  const state = linkState();

  if (state === "ok") {
    console.log(`✓ ${relative(root, link)} -> ../.skills`);
    return skillCode;
  }

  if (state !== "missing") {
    if (!force) {
      console.error(
        `✗ ${relative(root, link)} exists but is ${state}.\n` +
          `  Re-run with --force to replace it with a link to ../.skills.`,
      );
      return 1;
    }
    rmSync(link, { recursive: true, force: true });
  }

  try {
    symlinkSync("../.skills", link, process.platform === "win32" ? "junction" : "dir");
    console.log(`✓ ${relative(root, link)} -> ../.skills`);
    return skillCode;
  } catch (error) {
    console.error(`✗ could not create symlink: ${error.message}`);
    console.error("  On Windows without symlink privileges, enable Developer Mode or run as admin.");
    return 1;
  }
}

if (!existsSync(root)) {
  console.error("✗ cannot resolve repository root");
  process.exit(1);
}

process.exitCode = main();
