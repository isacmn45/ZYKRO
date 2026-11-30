/*
 * Copyright (C) 2011 The Android Open Source Project
 * Licensed under the Apache License, Version 2.0.
 * https://www.apache.org/licenses/LICENSE-2.0
 *
 * Prefijos de la ABI pública de hardware/audio.h y hardware/hardware.h, Android 13.
 * https://android.googlesource.com/platform/hardware/libhardware/+/android-13.0.0_r1/include/hardware/audio.h
 * Solo se accede a estos campos del objeto original. Los dispositivos y los
 * campos posteriores siguen perteneciendo al módulo de Android.
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

struct hw_device;
struct hw_module;
struct audio_device;
struct audio_input;
struct audio_output;

struct hw_methods {
    int (*open)(const struct hw_module *, const char *, struct hw_device **);
};

struct hw_module {
    uint32_t tag;
    uint16_t module_api_version;
    uint16_t hal_api_version;
    const char *id;
    const char *name;
    const char *author;
    struct hw_methods *methods;
    void *dso;
    uintptr_t reserved[25];
};

struct hw_device {
    uint32_t tag;
    uint32_t version;
    struct hw_module *module;
    uintptr_t reserved[12];
    int (*close)(struct hw_device *);
};

struct audio_stream {
    uint32_t (*get_sample_rate)(const struct audio_stream *);
    int (*set_sample_rate)(struct audio_stream *, uint32_t);
    size_t (*get_buffer_size)(const struct audio_stream *);
    uint32_t (*get_channels)(const struct audio_stream *);
    uint32_t (*get_format)(const struct audio_stream *);
    int (*set_format)(struct audio_stream *, uint32_t);
    int (*standby)(struct audio_stream *);
    int (*dump)(const struct audio_stream *, int);
    uint32_t (*get_device)(const struct audio_stream *);
    int (*set_device)(struct audio_stream *, uint32_t);
    int (*set_parameters)(struct audio_stream *, const char *);
    char *(*get_parameters)(const struct audio_stream *, const char *);
    int (*add_audio_effect)(const struct audio_stream *, void *);
    int (*remove_audio_effect)(const struct audio_stream *, void *);
};

struct audio_input {
    struct audio_stream common;
    int (*set_gain)(struct audio_input *, float);
    ssize_t (*read)(struct audio_input *, void *, size_t);
};

struct audio_output {
    struct audio_stream common;
    uint32_t (*get_latency)(const struct audio_output *);
    int (*set_volume)(struct audio_output *, float, float);
    ssize_t (*write)(struct audio_output *, const void *, size_t);
};

struct audio_device {
    struct hw_device common;
    uint32_t (*get_supported_devices)(const struct audio_device *);
    int (*init_check)(const struct audio_device *);
    int (*set_voice_volume)(struct audio_device *, float);
    int (*set_master_volume)(struct audio_device *, float);
    int (*get_master_volume)(struct audio_device *, float *);
    int (*set_mode)(struct audio_device *, int);
    int (*set_mic_mute)(struct audio_device *, bool);
    int (*get_mic_mute)(const struct audio_device *, bool *);
    int (*set_parameters)(struct audio_device *, const char *);
    char *(*get_parameters)(const struct audio_device *, const char *);
    size_t (*get_input_buffer_size)(const struct audio_device *, const void *);
    int (*open_output_stream)(struct audio_device *, int, uint32_t, uint32_t, void *, struct audio_output **, const char *);
    void (*close_output_stream)(struct audio_device *, struct audio_output *);
    int (*open_input_stream)(struct audio_device *, int, uint32_t, void *, struct audio_input **, uint32_t, const char *, int);
    void (*close_input_stream)(struct audio_device *, struct audio_input *);
};

_Static_assert(sizeof(struct hw_module) == (sizeof(void *) == 8 ? 248 : 128), "ABI hw_module_t");
_Static_assert(sizeof(struct hw_device) == (sizeof(void *) == 8 ? 120 : 64), "ABI hw_device_t");
_Static_assert(offsetof(struct audio_input, read) == (sizeof(void *) == 8 ? 120 : 60), "ABI audio_stream_in");
_Static_assert(offsetof(struct audio_output, write) == (sizeof(void *) == 8 ? 128 : 64), "ABI audio_stream_out");
_Static_assert(offsetof(struct audio_device, open_input_stream) == (sizeof(void *) == 8 ? 224 : 116), "ABI audio_hw_device");
