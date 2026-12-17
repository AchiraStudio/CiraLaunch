import { call } from "../lib/tauri";

export type MetadataProviderId = "auto" | "steam" | "xbox" | "igdb" | "rawg";

export interface UniversalMetadataItem {
    provider: "igdb" | "rawg" | "xbox" | "steam";
    external_id: string;
    title: string;
    release_date: string | null;
    developer: string | null;
    publisher: string | null;
    description: string | null;
    genres: string[];
    platforms: string[];
    rating: number | null;
    metacritic_score: number | null;
    cover_url: string | null;
    background_url: string | null;
    logo_url: string | null;
    steam_app_id: number | null;
}

export interface SteamGridDbArtwork {
    game_id: number;
    game_name: string;
    cover_url: string | null;
    background_url: string | null;
    logo_url: string | null;
}

export function searchMetadataProviders(query: string, provider: MetadataProviderId = "auto"): Promise<UniversalMetadataItem[]> {
    return call<UniversalMetadataItem[]>("search_metadata_providers", { query, provider });
}

export function fetchMetadataDetails(provider: string, externalId: string): Promise<UniversalMetadataItem> {
    return call<UniversalMetadataItem>("fetch_metadata_details", { provider, externalId });
}

export function fetchSteamGridDbArtwork(title: string): Promise<SteamGridDbArtwork> {
    return call<SteamGridDbArtwork>("search_steamgriddb_artwork", { title });
}

export const PROVIDER_LABEL: Record<string, string> = {
    auto: "Auto",
    steam: "Steam",
    xbox: "Xbox",
    igdb: "IGDB",
    rawg: "RAWG",
};

const sameName = (s: string) => s.replace(/[™®©]/g, "").normalize("NFKD").toLowerCase().replace(/[^a-z0-9]+/g, "");

/** The Steam App ID of the game with exactly this name, if Steam has one. */
export async function findSteamAppId(title: string): Promise<number | null> {
    if (!title.trim()) return null;
    const items = await searchMetadataProviders(title.replace(/[™®©]/g, ""), "steam").catch(() => []);
    return items.find((i) => i.steam_app_id && sameName(i.title) === sameName(title))?.steam_app_id ?? null;
}
