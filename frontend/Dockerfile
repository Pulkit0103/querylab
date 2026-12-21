# syntax=docker/dockerfile:1

# The web app as a container (used by the Helm chart). Vercel builds from
# source and does not use this file.
#
# BACKEND_URL is where `/api/*` is rewritten to. Next.js fixes rewrites at
# build time, so it is a build argument. The default matches the API Service
# the Helm chart creates for a release named `querylab`; with the chart's
# Ingress, `/api` goes straight to the API and the rewrite is not used.

# ---- dependencies -----------------------------------------------------------
FROM node:22-bookworm-slim AS deps
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund

# ---- build ------------------------------------------------------------------
FROM node:22-bookworm-slim AS build
WORKDIR /app
ARG BACKEND_URL=http://querylab-api:8080
ENV BACKEND_URL=${BACKEND_URL} \
    NEXT_OUTPUT=standalone \
    NEXT_TELEMETRY_DISABLED=1
COPY --from=deps /app/node_modules ./node_modules
COPY . .
RUN npm run build

# ---- runtime ----------------------------------------------------------------
FROM node:22-bookworm-slim
WORKDIR /app
ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1 \
    HOSTNAME=0.0.0.0 \
    PORT=3000
RUN useradd --system --uid 10001 --no-create-home querylab
COPY --from=build --chown=querylab /app/.next/standalone ./
COPY --from=build --chown=querylab /app/.next/static ./.next/static
COPY --from=build --chown=querylab /app/public ./public
USER querylab
EXPOSE 3000
CMD ["node", "server.js"]
