package fixtures.rewrites;

import java.util.List;

public class FinalLocals {
    int sum(List<Integer> values, int offset, int limit) {
        int total = offset;
        int count = 0;
        String label = "sum";
        int unassigned;
        for (int value : values) {
            total += value;
            count++;
        }
        for (Integer boxed : values) System.out.println(boxed);
        unassigned = count;
        Runnable report = () -> System.out.println(label);
        report.run();
        try {
            return total / limit;
        } catch (ArithmeticException e) {
            return unassigned;
        }
    }

    abstract static class Base { abstract void hook(int value); }
}
