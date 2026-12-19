"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, ApiError } from "@/lib/api-client";
import { widgetQueue, withRateLimitRetry } from "@/lib/run-queue";
import { useWorkspaceStore } from "@/stores/workspace-store";
import type { Dashboard, DashboardDetail, DashboardInput, Widget, WidgetInput, ChartConfig } from "@/types/dashboards";
import type { QueryResult } from "@/types/query";

export const dashboardKeys = {
  all: ["dashboards"] as const,
  list: (workspaceId: string | null) => ["dashboards", "list", workspaceId] as const,
  detail: (id: string) => ["dashboards", "detail", id] as const,
  widget: (dashboardId: string, widgetId: string) => ["dashboards", "widget", dashboardId, widgetId] as const,
};

const activeWorkspace = () => useWorkspaceStore.getState().activeWorkspaceId ?? undefined;

export function useDashboards() {
  const workspaceId = useWorkspaceStore((s) => s.activeWorkspaceId);
  return useQuery<Dashboard[], ApiError>({
    queryKey: dashboardKeys.list(workspaceId),
    queryFn: ({ signal }) =>
      api.get<Dashboard[]>("/api/dashboards", { signal, query: { workspace_id: workspaceId ?? undefined } }),
  });
}

export function useDashboard(id: string) {
  return useQuery<DashboardDetail, ApiError>({
    queryKey: dashboardKeys.detail(id),
    queryFn: ({ signal }) => api.get<DashboardDetail>(`/api/dashboards/${id}`, { signal }),
  });
}

function useInvalidate() {
  const qc = useQueryClient();
  return () => void qc.invalidateQueries({ queryKey: dashboardKeys.all });
}

export function useCreateDashboard() {
  const invalidate = useInvalidate();
  return useMutation<DashboardDetail, ApiError, DashboardInput>({
    mutationFn: (body) => api.post<DashboardDetail>("/api/dashboards", { workspace_id: activeWorkspace(), ...body }),
    onSuccess: invalidate,
  });
}

export function useUpdateDashboard(id: string) {
  const qc = useQueryClient();
  const invalidate = useInvalidate();
  return useMutation<DashboardDetail, ApiError, Partial<DashboardInput>>({
    mutationFn: (body) => api.put<DashboardDetail>(`/api/dashboards/${id}`, body),
    onSuccess: (d) => {
      qc.setQueryData(dashboardKeys.detail(id), d);
      invalidate();
    },
  });
}

export function useDeleteDashboard() {
  const invalidate = useInvalidate();
  return useMutation<void, ApiError, string>({
    mutationFn: (id) => api.delete<void>(`/api/dashboards/${id}`),
    onSuccess: invalidate,
  });
}

export function useAddWidget() {
  const invalidate = useInvalidate();
  return useMutation<Widget, ApiError, { dashboardId: string; body: WidgetInput }>({
    mutationFn: ({ dashboardId, body }) => api.post<Widget>(`/api/dashboards/${dashboardId}/widgets`, body),
    onSuccess: invalidate,
  });
}

export interface WidgetChanges {
  title?: string;
  chart?: ChartConfig;
  width?: number;
  height?: number;
}

export function useUpdateWidget(dashboardId: string) {
  const qc = useQueryClient();
  return useMutation<Widget, ApiError, { id: string; changes: WidgetChanges }>({
    mutationFn: ({ id, changes }) => api.put<Widget>(`/api/dashboards/${dashboardId}/widgets/${id}`, changes),
    onSuccess: (widget) =>
      qc.setQueryData<DashboardDetail>(dashboardKeys.detail(dashboardId), (d) =>
        d ? { ...d, widgets: d.widgets.map((w) => (w.id === widget.id ? widget : w)) } : d,
      ),
  });
}

export function useDeleteWidget(dashboardId: string) {
  const qc = useQueryClient();
  const invalidate = useInvalidate();
  return useMutation<void, ApiError, string>({
    mutationFn: (id) => api.delete<void>(`/api/dashboards/${dashboardId}/widgets/${id}`),
    onSuccess: (_, id) => {
      qc.setQueryData<DashboardDetail>(dashboardKeys.detail(dashboardId), (d) =>
        d ? { ...d, widgets: d.widgets.filter((w) => w.id !== id) } : d,
      );
      invalidate();
    },
  });
}

export function useReorderWidgets(dashboardId: string) {
  const qc = useQueryClient();
  return useMutation<DashboardDetail, ApiError, string[]>({
    mutationFn: (widgets) => api.put<DashboardDetail>(`/api/dashboards/${dashboardId}/layout`, { widgets }),
    // Show the new order at once; the server's answer confirms it.
    onMutate: (order) =>
      qc.setQueryData<DashboardDetail>(dashboardKeys.detail(dashboardId), (d) =>
        d
          ? {
              ...d,
              widgets: order
                .map((id) => d.widgets.find((w) => w.id === id))
                .filter((w): w is Widget => !!w),
            }
          : d,
      ),
    onSuccess: (d) => qc.setQueryData(dashboardKeys.detail(dashboardId), d),
  });
}

/**
 * A widget's data: its saved query, run read-only on the server. Runs are
 * queued (two at a time) and retried when rate-limited.
 */
export function useWidgetResult(dashboardId: string, widgetId: string, refetchInterval: number | false) {
  return useQuery<QueryResult, ApiError>({
    queryKey: dashboardKeys.widget(dashboardId, widgetId),
    queryFn: () =>
      widgetQueue.run(() =>
        withRateLimitRetry(() => api.post<QueryResult>(`/api/dashboards/${dashboardId}/widgets/${widgetId}/run`)),
      ),
    refetchInterval,
    refetchOnWindowFocus: false,
    retry: false,
    staleTime: 30_000,
  });
}
