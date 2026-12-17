import { invoke } from '@tauri-apps/api/core';

interface TrackState {
    buffer?: AudioBuffer; // Used only for SFX
    offset: number;     
    startTime: number;  
    isPlaying: boolean;
}

class SmartAudioEngine {
    private ctx: AudioContext | null = null;
    private tracks = new Map<string, TrackState>();
    
    private lastAchievementSoundTime: number = 0;

    private getMimeType(path: string): string {
        const ext = path.split('.').pop()?.toLowerCase();
        if (ext === 'ogg') return 'audio/ogg';
        if (ext === 'wav') return 'audio/wav';
        if (ext === 'flac') return 'audio/flac';
        if (ext === 'm4a') return 'audio/mp4';
        return 'audio/mpeg'; 
    }

    init() {
        if (!this.ctx) this.ctx = new (window.AudioContext || (window as any).webkitAudioContext)();
    }

    // Settings are pushed in by the settings store, so hot paths (every UI click
    // sound, every BGM change) no longer cost an IPC round-trip + SQLite read.
    private cachedSettings: Record<string, any> | null = null;

    applySettings(settings: Record<string, any> | null) {
        this.cachedSettings = settings;
    }

    async getVolumeSettings() {
        try {
            const settings = this.cachedSettings ?? await invoke<any>("get_app_settings");
            return {
                sfx: (settings.volume_sfx ?? 80) / 100,
                enabled: settings.enable_notifications ?? true,
                globalAchSoundPath: settings.default_ach_sound_path || null,
            };
        } catch {
            return { 
                sfx: 0.8, enabled: true, globalAchSoundPath: null,
            };
        }
    }

    // ── SFX Engine (Uses AudioContext) ──
    
    async loadSFX(path: string): Promise<AudioBuffer> {
        this.init();
        let url = path;
        let requiresCleanup = false;

        if (path.startsWith('http') || path.startsWith('data:') || (!path.includes('\\') && !path.includes(':/'))) {
            // It's a relative URL, a web URL, or data URI
            url = /^(https?:|data:)/.test(path) ? path : '/' + path.replace(/^\/+/, '');
        } else {
            // Absolute local path
            try {
                const buffer = await invoke<ArrayBuffer>("read_local_file_bytes", { path });
                const blob = new Blob([buffer], { type: this.getMimeType(path) });
                url = URL.createObjectURL(blob);
                requiresCleanup = true;
            } catch (e) {
                console.error("Failed to read local SFX via IPC", e);
                throw e;
            }
        }
        
        const response = await fetch(url);
        const arrayBuffer = await response.arrayBuffer();
        const buffer = await this.ctx!.decodeAudioData(arrayBuffer);
        
        if (requiresCleanup) URL.revokeObjectURL(url);
        return buffer;
    }

    analyzeSilence(buffer: AudioBuffer, threshold = 0.01) {
        const data = buffer.getChannelData(0);
        let start = 0;
        let end = data.length - 1;

        for (let i = 0; i < data.length; i++) {
            if (Math.abs(data[i]) > threshold) { start = i; break; }
        }

        for (let i = data.length - 1; i >= 0; i--) {
            if (Math.abs(data[i]) > threshold) { end = i; break; }
        }

        return {
            startTime: start / buffer.sampleRate,
            duration: Math.max(0.5, (end - start) / buffer.sampleRate)
        };
    }

    async playAchievement(gameSpecificPath: string | null | undefined): Promise<number> {
        this.init();
        if (!this.ctx) return 5000;

        if (this.ctx.state === 'suspended') {
            await this.ctx.resume().catch(() => { });
        }

        const settings = await this.getVolumeSettings();
        if (!settings.enabled) return 5000;

        const path = gameSpecificPath || settings.globalAchSoundPath;

        if (!path) {
            const playNow = Date.now();
            if (playNow - this.lastAchievementSoundTime > 500) {
                this.playFallbackSynthSound(settings.sfx);
                this.lastAchievementSoundTime = playNow;
            }
            return 5000;
        }

        try {
            const buffer = await this.loadSFX(path);
            const { startTime, duration } = this.analyzeSilence(buffer);

            const playNow = Date.now();
            if (playNow - this.lastAchievementSoundTime > 500) {
                const source = this.ctx.createBufferSource();
                source.buffer = buffer;

                const sfxGain = this.ctx.createGain();
                sfxGain.gain.value = settings.sfx;

                source.connect(sfxGain);
                sfxGain.connect(this.ctx.destination);

                source.start(0, startTime, duration);
                this.lastAchievementSoundTime = playNow;
            }

            return Math.max(3000, (duration * 1000) + 1500);
        } catch (e) {
            console.error("Failed to play custom achievement sound", e);
            const playNow = Date.now();
            if (playNow - this.lastAchievementSoundTime > 500) {
                this.playFallbackSynthSound(settings.sfx);
                this.lastAchievementSoundTime = playNow;
            }
            return 5000;
        }
    }

    playFallbackSynthSound(volume = 0.8) {
        this.init();
        if (!this.ctx) return;

        if (this.ctx.state === 'suspended') {
            this.ctx.resume().catch(() => { });
        }

        try {
            const sfxGain = this.ctx.createGain();
            sfxGain.gain.setValueAtTime(volume * 0.3, this.ctx.currentTime);
            sfxGain.gain.exponentialRampToValueAtTime(0.001, this.ctx.currentTime + 0.8);
            sfxGain.connect(this.ctx.destination);

            [880, 1100, 1320].forEach((freq, i) => {
                const osc = this.ctx!.createOscillator();
                osc.type = "sine";
                osc.frequency.setValueAtTime(freq, this.ctx!.currentTime + i * 0.1);
                osc.connect(sfxGain);
                osc.start(this.ctx!.currentTime + i * 0.1);
                osc.stop(this.ctx!.currentTime + i * 0.1 + 0.2);
            });
        } catch { }
    }

    async playUI(soundFile: string) {
        this.init();
        if (!this.ctx) return;
        
        if (this.ctx.state === 'suspended') {
            await this.ctx.resume().catch(() => { });
        }
        
        const settings = await this.getVolumeSettings();
        if (!settings.enabled) return;
        
        try {
            // Root-relative: a relative path breaks on nested routes such as /game/:id
            const url = '/' + soundFile.replace(/^\/+/, '');
            let state = this.tracks.get(url);
            
            if (!state) {
                const buffer = await this.loadSFX(url);
                state = { buffer, offset: 0, startTime: 0, isPlaying: false };
                this.tracks.set(url, state);
                
                if (this.tracks.size > 10) {
                    for (const [k, v] of this.tracks.entries()) {
                        if (!v.isPlaying) { this.tracks.delete(k); break; }
                    }
                }
            }
            
            if (!state.buffer) return;
            
            const source = this.ctx.createBufferSource();
            source.buffer = state.buffer;
            
            const sfxGain = this.ctx.createGain();
            sfxGain.gain.value = settings.sfx;
            
            source.connect(sfxGain);
            sfxGain.connect(this.ctx.destination);
            
            source.start(0);
        } catch(e) {
            console.error(`Failed to play UI sound ${soundFile}:`, e);
        }
    }
}

export const smartAudio = new SmartAudioEngine();

if (typeof document !== "undefined") {
    document.addEventListener("mousedown", () => smartAudio.init(), { once: true });
    document.addEventListener("keydown", () => smartAudio.init(), { once: true });
}