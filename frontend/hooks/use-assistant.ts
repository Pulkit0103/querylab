"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useAuthOptions } from "@/hooks/use-account";
import { api, ApiError } from "@/lib/api-client";
import type { AssistantReply, AssistantUsage, SqlFailure, WorkspaceAssistant } from "@/types/assistant";

export const assistantKeys = {
  workspace: (id: string) => ["assistant", "workspace", id] as const,
  usage: (id: string) => ["assistant", "usage", id] as const,
};

/**
 * The assistant's settings for a workspace, and whether the signed-in member
 * can use it there. Not fetched when the server has no assistant.
 */
export function useWorkspaceAssistant(workspaceId: string | null | undefined) {
  const options = useAuthOptions();
  const serverHasAssistant = options.data?.assistant === true;
  return useQuery<WorkspaceAssistant, ApiError>({
    queryKey: assistantKeys.workspace(workspaceId ?? "none"),
    queryFn: ({ signal }) => api.get<WorkspaceAssistant>(`/api/workspaces/${workspaceId}/assistant`, { signal }),
    enabled: !!workspaceId && serverHasAssistant,
    staleTime: 60_000,
  });
}

export function useUpdateWorkspaceAssistant(workspaceId: string) {
  const qc = useQueryClient();
  return useMutation<WorkspaceAssistant, ApiError, { enabled?: boolean; sample_values?: boolean }>({
    mutationFn: (body) => api.put<WorkspaceAssistant>(`/api/workspaces/${workspaceId}/assistant`, body),
    onSuccess: (settings) => qc.setQueryData(assistantKeys.workspace(workspaceId), settings),
  });
}

export function useAssistantUsage(workspaceId: string | null | undefined, enabled: boolean) {
  return useQuery<AssistantUsage, ApiError>({
    queryKey: assistantKeys.usage(workspaceId ?? "none"),
    queryFn: ({ signal }) =>
      api.get<AssistantUsage>("/api/assistant/usage", { signal, query: { workspace_id: workspaceId ?? undefined } }),
    enabled: !!workspaceId && enabled,
  });
}

export type AssistantRequest =
  | { action: "explain"; connection_id: string; sql: string }
  | { action: "fix"; connection_id: string; sql: string; error: SqlFailure };

/** Asks the assistant to explain or fix SQL; nothing runs. */
export function useAskAssistant() {
  const qc = useQueryClient();
  return useMutation<AssistantReply, ApiError, AssistantRequest>({
    mutationFn: ({ action, ...body }) => api.post<AssistantReply>(`/api/assistant/${action}`, body),
    onSettled: () => void qc.invalidateQueries({ queryKey: ["assistant", "usage"] }),
  });
}
