package io.github.fes.festerm;

import java.util.Arrays;

public final class BackgroundTransferProgressTest {
    public static void main(String[] args) {
        BackgroundTransferProgress progress = new BackgroundTransferProgress();
        require(progress.isEmpty(), "starts empty");
        require(progress.add(17) && !progress.add(17), "duplicate starts are ignored");
        require(progress.scaledProgress() == BackgroundTransferProgress.INDETERMINATE, "unknown total");
        require(progress.update(17, 50, 100) && progress.scaledProgress() == 500, "measured progress");
        require(progress.update(17, 5, -1) && progress.scaledProgress() == 500,
            "late progress does not reset a known total or completed bytes");

        long[] beforeSecondStart = progress.tokens();
        require(progress.add(18), "second start");
        require(Arrays.equals(beforeSecondStart, new long[] {17}), "old actions retain their original recipients");
        require(progress.update(18, 20, 100) && progress.scaledProgress() == 350, "aggregate progress");
        require(progress.remove(17) && !progress.remove(17) && !progress.update(17, 99, 100),
            "retired attempt never receives stale progress or finish");
        require(Arrays.equals(progress.tokens(), new long[] {18}), "second attempt stays active");
        progress.update(18, Long.MAX_VALUE, Long.MAX_VALUE);
        progress.add(19);
        progress.update(19, Long.MAX_VALUE, Long.MAX_VALUE);
        require(progress.scaledProgress() == BackgroundTransferProgress.SCALE, "aggregate does not overflow");
        progress.remove(18);
        progress.remove(19);
        require(progress.isEmpty(), "final removal settles the service state");
        System.out.println("Android background transfer progress tests passed");
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }
}
