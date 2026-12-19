import type { Metadata } from "next";
import Link from "next/link";
import { cookies } from "next/headers";
import {
  ArrowRight,
  Boxes,
  Database,
  FileUp,
  GitCompareArrows,
  Gauge,
  LockKeyhole,
  Network,
  ShieldCheck,
  SquareTerminal,
  Table2,
  Users,
} from "lucide-react";

import { LandingDemoCta } from "@/components/demo/landing-demo-cta";
import { Logo } from "@/components/layout/logo";
import { buttonVariants } from "@/components/ui/button";
import { SESSION_COOKIES } from "@/lib/auth";
import { cn } from "@/lib/utils";

export const metadata: Metadata = {
  title: { absolute: "QueryLab — the SQL workspace for PostgreSQL teams" },
  description:
    "Write and run SQL in the browser, explore schemas and ER diagrams, read execution plans, diff schemas, import data and share it all with your team.",
};

const FEATURES = [
  {
    icon: SquareTerminal,
    title: "SQL editor",
    text: "Monaco with schema-aware autocomplete, tabs, formatting, cancellation and results you can filter, sort and export.",
  },
  {
    icon: Database,
    title: "Schema explorer",
    text: "Tables, views, functions, triggers, sequences and types, with generated DDL and instant search.",
  },
  {
    icon: Network,
    title: "ER diagrams",
    text: "Auto-laid-out relationship diagrams with cardinality, saved layouts and image export.",
  },
  {
    icon: Gauge,
    title: "Plans and performance",
    text: "Visual EXPLAIN ANALYZE, saved plans to compare, query fingerprints and live database monitoring.",
  },
  {
    icon: Table2,
    title: "Table editor",
    text: "Browse and edit rows with a reviewed change set, generated SQL and safe, transactional apply.",
  },
  {
    icon: GitCompareArrows,
    title: "Schema diff and migrations",
    text: "Compare two databases, generate migration scripts and apply or roll back versioned migrations.",
  },
  {
    icon: FileUp,
    title: "Import, export, mock data",
    text: "Stream CSV, JSON and Excel in and out, and generate realistic data that respects your constraints.",
  },
  {
    icon: Users,
    title: "Team workspaces",
    text: "Roles, per-connection access, invitations and shared queries and snippets — without sharing passwords.",
  },
];

const TRUST = [
  { icon: LockKeyhole, text: "Credentials encrypted at rest, never sent back to the browser" },
  { icon: ShieldCheck, text: "Read-only execution by default, with production guardrails" },
  { icon: Boxes, text: "Audit log, two-factor sign-in and session management" },
];

export default async function Landing() {
  const store = await cookies();
  const signedIn = SESSION_COOKIES.some((name) => store.has(name));

  return (
    <div className="h-dvh overflow-y-auto">
      <header className="sticky top-0 z-10 border-b bg-background/80 backdrop-blur">
        <div className="mx-auto flex h-14 max-w-6xl items-center gap-4 px-4">
          <Logo />
          <nav className="ml-auto flex items-center gap-2">
            {signedIn ? (
              <Link href="/editor" className={cn(buttonVariants({ size: "sm", variant: "default" }), "")}>
                Open QueryLab <ArrowRight className="size-3.5" />
              </Link>
            ) : (
              <>
                <Link href="/login" className={cn(buttonVariants({ size: "sm", variant: "ghost" }), "")}>
                  Sign in
                </Link>
                <Link href="/register" className={cn(buttonVariants({ size: "sm", variant: "default" }), "bg-brand text-brand-foreground hover:bg-brand/85")}>
                  Get started
                </Link>
              </>
            )}
          </nav>
        </div>
      </header>

      <main>
        <section className="relative overflow-hidden border-b">
          <div
            aria-hidden
            className="absolute inset-0"
            style={{
              background:
                "radial-gradient(ellipse at top, color-mix(in oklch, var(--brand) 12%, transparent), transparent 60%)",
            }}
          />
          <div className="relative mx-auto grid max-w-6xl gap-10 px-4 py-16 md:py-24 lg:grid-cols-[1.1fr_1fr] lg:items-center">
            <div>
              <p className="mb-3 inline-flex items-center gap-1.5 rounded-full border bg-background/60 px-3 py-1 text-xs text-muted-foreground">
                <span className="size-1.5 rounded-full bg-brand" /> For PostgreSQL
              </p>
              <h1 className="text-4xl font-semibold tracking-tight text-balance md:text-5xl">
                The SQL workspace for PostgreSQL teams
              </h1>
              <p className="mt-4 max-w-xl text-base text-muted-foreground md:text-lg">
                Write and run SQL in the browser, explore schemas, read execution plans, ship migrations and share it all
                with your team — with credentials encrypted and read-only execution by default.
              </p>
              <div className="mt-8 flex flex-wrap gap-3">
                {signedIn ? (
                  <Link href="/editor" className={cn(buttonVariants({ size: "lg", variant: "default" }), "bg-brand text-brand-foreground hover:bg-brand/85")}>
                    Open QueryLab <ArrowRight className="size-4" />
                  </Link>
                ) : (
                  <Link href="/register" className={cn(buttonVariants({ size: "lg", variant: "default" }), "bg-brand text-brand-foreground hover:bg-brand/85")}>
                    Create a free account <ArrowRight className="size-4" />
                  </Link>
                )}
                {!signedIn && <LandingDemoCta />}
              </div>
              <p className="mt-3 text-xs text-muted-foreground">
                The live demo opens a shared, read-only sample company database. No sign-up needed.
              </p>
            </div>
            <pre
              aria-label="Example query"
              className="overflow-x-auto rounded-xl border bg-background/70 p-6 font-mono text-[13px] leading-6 text-muted-foreground shadow-2xl"
            >
              <span className="text-brand">SELECT</span> date_trunc(<span className="text-success">&apos;month&apos;</span>, ordered_at) <span className="text-brand">AS</span> month,{"\n"}
              {"       "}<span className="text-brand">count</span>(*) <span className="text-brand">AS</span> orders,{"\n"}
              {"       "}<span className="text-brand">sum</span>(total) <span className="text-brand">AS</span> revenue{"\n"}
              <span className="text-brand">FROM</span> sales.orders{"\n"}
              <span className="text-brand">WHERE</span> status <span className="text-brand">IN</span> (<span className="text-success">&apos;paid&apos;</span>, <span className="text-success">&apos;shipped&apos;</span>){"\n"}
              <span className="text-brand">GROUP BY</span> 1 <span className="text-brand">ORDER BY</span> 1;{"\n\n"}
              <span className="text-muted-foreground/70">-- 12 rows · 18 ms · read-only</span>
            </pre>
          </div>
        </section>

        <section className="mx-auto max-w-6xl px-4 py-16" aria-labelledby="features">
          <h2 id="features" className="text-2xl font-semibold tracking-tight">
            Everything you reach for, in one place
          </h2>
          <p className="mt-2 max-w-2xl text-sm text-muted-foreground">
            From the first query to the migration that ships it, without juggling desktop clients and spreadsheets.
          </p>
          <div className="mt-8 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
            {FEATURES.map(({ icon: Icon, title, text }) => (
              <div key={title} className="rounded-lg border bg-card p-5">
                <Icon className="size-5 text-brand" aria-hidden />
                <h3 className="mt-3 text-sm font-semibold">{title}</h3>
                <p className="mt-1.5 text-sm text-muted-foreground">{text}</p>
              </div>
            ))}
          </div>
        </section>

        <section className="border-y bg-panel" aria-label="Security">
          <div className="mx-auto grid max-w-6xl gap-6 px-4 py-10 md:grid-cols-3">
            {TRUST.map(({ icon: Icon, text }) => (
              <div key={text} className="flex items-start gap-3 text-sm">
                <Icon className="mt-0.5 size-4 shrink-0 text-brand" aria-hidden />
                <span>{text}</span>
              </div>
            ))}
          </div>
        </section>

        <section className="mx-auto max-w-6xl px-4 py-16 text-center">
          <h2 className="text-2xl font-semibold tracking-tight">Connect your first database in a minute</h2>
          <p className="mx-auto mt-2 max-w-xl text-sm text-muted-foreground">
            Paste a connection string, test it, and start querying. Invite your team when you are ready.
          </p>
          <div className="mt-6 flex flex-wrap justify-center gap-3">
            <Link href={signedIn ? "/editor" : "/register"} className={cn(buttonVariants({ size: "lg", variant: "default" }), "bg-brand text-brand-foreground hover:bg-brand/85")}>
              {signedIn ? "Open QueryLab" : "Get started free"} <ArrowRight className="size-4" />
            </Link>
            {!signedIn && <LandingDemoCta />}
          </div>
        </section>
      </main>

      <footer className="border-t">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-4 px-4 py-6 text-xs text-muted-foreground">
          <Logo />
          <span className="ml-auto">PostgreSQL is a trademark of the PostgreSQL Community Association.</span>
        </div>
      </footer>
    </div>
  );
}
