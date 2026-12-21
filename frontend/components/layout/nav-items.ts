import {
  Activity,
  ArrowDownUp,
  Bookmark,
  CalendarClock,
  Database,
  FolderGit2,
  Gauge,
  GitCompareArrows,
  History,
  Home,
  LayoutDashboard,
  Network,
  ScrollText,
  Users,
  Settings,
  ShieldHalf,
  SquareTerminal,
  Table2,
  type LucideIcon,
} from "lucide-react";

export interface NavItem {
  href: string;
  label: string;
  icon: LucideIcon;
  /** Shown to platform admins only. */
  adminOnly?: boolean;
}

export const navItems: NavItem[] = [
  { href: "/dashboard", label: "Overview", icon: Home },
  { href: "/dashboards", label: "Dashboards", icon: LayoutDashboard },
  { href: "/schedules", label: "Schedules", icon: CalendarClock },
  { href: "/editor", label: "SQL Editor", icon: SquareTerminal },
  { href: "/explorer", label: "Database Explorer", icon: Database },
  { href: "/tables", label: "Table Editor", icon: Table2 },
  { href: "/diagrams", label: "ER Diagrams", icon: Network },
  { href: "/monitoring", label: "Monitoring", icon: Activity },
  { href: "/analyzer", label: "Analyzer", icon: Gauge },
  { href: "/schema-diff", label: "Schema Diff", icon: GitCompareArrows },
  { href: "/migrations", label: "Migrations", icon: FolderGit2 },
  { href: "/data", label: "Import / Export", icon: ArrowDownUp },
  { href: "/saved", label: "Saved Queries", icon: Bookmark },
  { href: "/history", label: "Query History", icon: History },
  { href: "/team", label: "Team Workspace", icon: Users },
  { href: "/audit", label: "Audit Logs", icon: ScrollText },
  { href: "/settings", label: "Settings", icon: Settings },
  { href: "/admin", label: "Admin", icon: ShieldHalf, adminOnly: true },
];
