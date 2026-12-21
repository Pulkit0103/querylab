{{- define "querylab.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{- define "querylab.fullname" -}}
{{- if .Values.fullnameOverride -}}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" -}}
{{- else -}}
{{- $name := default .Chart.Name .Values.nameOverride -}}
{{- if contains $name .Release.Name -}}
{{- .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- else -}}
{{- printf "%s-%s" .Release.Name $name | trunc 63 | trimSuffix "-" -}}
{{- end -}}
{{- end -}}
{{- end -}}

{{- define "querylab.labels" -}}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" }}
app.kubernetes.io/name: {{ include "querylab.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end -}}

{{/* Selector labels; call with (dict "ctx" $ "component" "api"). */}}
{{- define "querylab.selectorLabels" -}}
app.kubernetes.io/name: {{ include "querylab.name" .ctx }}
app.kubernetes.io/instance: {{ .ctx.Release.Name }}
app.kubernetes.io/component: {{ .component }}
{{- end -}}

{{- define "querylab.image" -}}
{{- printf "%s:%s" .image.repository (default .appVersion .image.tag) -}}
{{- end -}}

{{/* Settings the chart refuses, so a bad release fails at install time. */}}
{{- define "querylab.validate" -}}
{{- if and (gt (int .Values.api.replicas) 1) (not .Values.redis.urlSecret.name) -}}
{{- fail "api.replicas > 1 needs Redis: set redis.urlSecret.name (shared rate limits and query cancellation)" -}}
{{- end -}}
{{- if not .Values.api.secret.name -}}
{{- fail "api.secret.name is required (a Secret with the database URL and encryption key)" -}}
{{- end -}}
{{- $a := .Values.assistant -}}
{{- if not (has $a.provider (list "gemini" "anthropic")) -}}
{{- fail (printf "assistant.provider must be gemini or anthropic, not %q" $a.provider) -}}
{{- end -}}
{{- if not (has $a.tier (list "free" "paid")) -}}
{{- fail (printf "assistant.tier must be free or paid, not %q" $a.tier) -}}
{{- end -}}
{{- if $a.enabled -}}
{{- $key := index $a $a.provider "apiKey" -}}
{{- if or (not $key.existingSecret) (not $key.key) -}}
{{- fail (printf "assistant.enabled needs assistant.%s.apiKey.existingSecret and .key" $a.provider) -}}
{{- end -}}
{{- end -}}
{{- range $action, $_ := $a.modelPerAction -}}
{{- if not (has $action (list "explain" "fix" "ask" "optimize")) -}}
{{- fail (printf "assistant.modelPerAction: unknown action %q" $action) -}}
{{- end -}}
{{- end -}}
{{- range $action, $effort := $a.effort -}}
{{- if not (has $action (list "explain" "fix" "ask" "optimize")) -}}
{{- fail (printf "assistant.effort: unknown action %q" $action) -}}
{{- end -}}
{{- if not (has $effort (list "low" "medium" "high")) -}}
{{- fail (printf "assistant.effort.%s must be low, medium or high" $action) -}}
{{- end -}}
{{- end -}}
{{- end -}}
