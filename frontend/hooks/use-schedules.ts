"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, ApiError } from "@/lib/api-client";
import { useWorkspaceStore } from "@/stores/workspace-store";
import type { Schedule, ScheduleInput, ScheduleRun } from "@/types/schedules";

export const scheduleKeys = {
  all: ["schedules"] as const,
  list: (workspaceId: string | null) => ["schedules", "list", workspaceId] as const,
  runs: (id: string) => ["schedules", "runs", id] as const,
};

export function useSchedules() {
  const workspaceId = useWorkspaceStore((s) => s.activeWorkspaceId);
  return useQuery<Schedule[], ApiError>({
    queryKey: scheduleKeys.list(workspaceId),
    queryFn: ({ signal }) =>
      api.get<Schedule[]>("/api/schedules", { signal, query: { workspace_id: workspaceId ?? undefined } }),
    // Next run and last status move on their own.
    refetchInterval: 60_000,
  });
}

export function useScheduleRuns(id: string | null) {
  return useQuery<ScheduleRun[], ApiError>({
    queryKey: scheduleKeys.runs(id ?? "none"),
    queryFn: ({ signal }) => api.get<ScheduleRun[]>(`/api/schedules/${id}/runs`, { signal }),
    enabled: !!id,
  });
}

function useInvalidate() {
  const qc = useQueryClient();
  return () => void qc.invalidateQueries({ queryKey: scheduleKeys.all });
}

export function useCreateSchedule() {
  const invalidate = useInvalidate();
  return useMutation<Schedule, ApiError, ScheduleInput>({
    mutationFn: (body) => api.post<Schedule>("/api/schedules", body),
    onSuccess: invalidate,
  });
}

export function useUpdateSchedule() {
  const invalidate = useInvalidate();
  return useMutation<Schedule, ApiError, { id: string; body: Partial<ScheduleInput> }>({
    mutationFn: ({ id, body }) => api.put<Schedule>(`/api/schedules/${id}`, body),
    onSuccess: invalidate,
  });
}

export function useDeleteSchedule() {
  const invalidate = useInvalidate();
  return useMutation<void, ApiError, string>({
    mutationFn: (id) => api.delete<void>(`/api/schedules/${id}`),
    onSuccess: invalidate,
  });
}

/** Runs and delivers now; resolves with the recorded run. */
export function useRunSchedule() {
  const invalidate = useInvalidate();
  return useMutation<ScheduleRun, ApiError, string>({
    mutationFn: (id) => api.post<ScheduleRun>(`/api/schedules/${id}/run`),
    onSettled: invalidate,
  });
}
