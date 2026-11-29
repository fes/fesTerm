package io.github.fes.festerm;

import java.util.LinkedHashMap;

/** Progress and notification cancel targets for the attempts in the service. */
final class BackgroundTransferProgress {
    static final int INDETERMINATE = -1;
    static final int SCALE = 1000;

    private static final class Progress {
        long completed;
        long total = -1;
    }

    private final LinkedHashMap<Long, Progress> attempts = new LinkedHashMap<>();

    boolean add(long token) {
        return attempts.putIfAbsent(token, new Progress()) == null;
    }

    boolean remove(long token) {
        return attempts.remove(token) != null;
    }

    boolean isEmpty() {
        return attempts.isEmpty();
    }

    long[] tokens() {
        return attempts.keySet().stream().mapToLong(Long::longValue).toArray();
    }

    boolean update(long token, long completed, long total) {
        Progress progress = attempts.get(token);
        if (progress == null) return false;
        progress.completed = Math.max(progress.completed, completed);
        if (total >= 0) progress.total = total;
        return true;
    }

    int scaledProgress() {
        double completed = 0;
        double total = 0;
        for (Progress progress : attempts.values()) {
            if (progress.total < 0) return INDETERMINATE;
            completed += Math.min(progress.completed, progress.total);
            total += progress.total;
        }
        return total > 0 ? (int) (SCALE * (completed / total)) : INDETERMINATE;
    }
}
