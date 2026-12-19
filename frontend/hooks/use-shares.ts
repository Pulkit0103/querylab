"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, ApiError } from "@/lib/api-client";
import { useWorkspaceStore } from "@/stores/workspace-store";
import type { CreatedShare, CreateShareInput, PublicShare, ShareLink } from "@/types/shares";

export const shareKeys = {
  all: ["shares"] as const,
  list: (workspaceId: string | null) => ["shares", "list", workspaceId] as const,
  public: (token: string) => ["shares", "public", token] as const,
};

export function useShares() {
  const workspaceId = useWorkspaceStore((s) => s.activeWorkspaceId);
  return useQuery<ShareLink[], ApiError>({
    queryKey: shareKeys.list(workspaceId),
    queryFn: ({ signal }) =>
      api.get<ShareLink[]>("/api/shares", { signal, query: { workspace_id: workspaceId ?? undefined } }),
  });
}

function useInvalidate() {
  const qc = useQueryClient();
  return () => void qc.invalidateQueries({ queryKey: shareKeys.all });
}

export function useCreateShare() {
  const invalidate = useInvalidate();
  return useMutation<CreatedShare, ApiError, CreateShareInput>({
    mutationFn: (body) => api.post<CreatedShare>("/api/shares", body),
    onSuccess: invalidate,
  });
}

export function useRevokeShare() {
  const invalidate = useInvalidate();
  return useMutation<ShareLink, ApiError, string>({
    mutationFn: (id) => api.post<ShareLink>(`/api/shares/${id}/revoke`),
    onSuccess: invalidate,
  });
}

export function useRefreshShare() {
  const invalidate = useInvalidate();
  return useMutation<ShareLink, ApiError, string>({
    mutationFn: (id) => api.post<ShareLink>(`/api/shares/${id}/refresh`),
    onSuccess: invalidate,
  });
}

/** Public: no account needed. */
export function usePublicShare(token: string) {
  return useQuery<PublicShare, ApiError>({
    queryKey: shareKeys.public(token),
    queryFn: ({ signal }) => api.get<PublicShare>(`/api/public/shares/${encodeURIComponent(token)}`, { signal }),
    retry: false,
    refetchOnWindowFocus: false,
  });
}
