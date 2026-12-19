"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, ApiError } from "@/lib/api-client";

export type TokenScope = "read" | "query" | "write";

export interface ApiToken {
  id: string;
  name: string;
  prefix: string;
  scope: TokenScope;
  expires_at: string | null;
  last_used_at: string | null;
  revoked_at: string | null;
  created_at: string;
}

export interface CreatedToken extends ApiToken {
  /** Shown once. */
  secret: string;
}

const key = ["api-tokens"] as const;

export function useApiTokens(enabled = true) {
  return useQuery<ApiToken[], ApiError>({
    queryKey: key,
    queryFn: ({ signal }) => api.get<ApiToken[]>("/api/api-tokens", { signal }),
    enabled,
  });
}

export function useCreateApiToken() {
  const qc = useQueryClient();
  return useMutation<CreatedToken, ApiError, { name: string; scope: TokenScope; expires_in_days: number | null }>({
    mutationFn: (body) => api.post<CreatedToken>("/api/api-tokens", body),
    onSuccess: () => void qc.invalidateQueries({ queryKey: key }),
  });
}

export function useRevokeApiToken() {
  const qc = useQueryClient();
  return useMutation<void, ApiError, string>({
    mutationFn: (id) => api.delete<void>(`/api/api-tokens/${id}`),
    onSuccess: () => void qc.invalidateQueries({ queryKey: key }),
  });
}
