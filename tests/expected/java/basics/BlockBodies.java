package fixtures.basics;

import java.util.List;
import java.util.Map;
import java.util.Optional;

public class BlockBodies {

    private Object current;

    static void both(Runnable first, Runnable second) {
    }

    List<Object> initializedSwitch(Object signal, List<String> names) {
        final List<Object> results = switch (signal) {
            case Integer number -> List.of(
                String.valueOf(number),
                names.subList(0, Math.min(number, names.size())),
                names.stream().filter(name -> name.length() > number).toList());
            case String text -> {
                yield List.of(text);
            }
            default -> List.of();
        };

        return results;
    }

    void nestedHug(Optional<String> first, Optional<Integer> second) {
        first.ifPresent(name -> second.filter(count -> count > 0).ifPresent(count -> {
            this.current = name.repeat(count);
        }));
    }

    void twoBlockLambdas(Optional<String> value) {
        value.ifPresentOrElse(text -> {
            this.current = text;
        }, () -> {
            this.current = null;
        });
    }

    void twoAnonymousClasses() {
        both(new Runnable() {
            @Override
            public void run() {
                current = "first";
            }
        }, new Runnable() {
            @Override
            public void run() {
                current = "second";
            }
        });
    }

    List<String> switchLambdaInChain(Map<String, Integer> modes) {
        return modes.keySet().stream()
            .filter(key -> switch (modes.get(key)) {
                case 0 -> true;
                default -> false;
            })
            .toList();
    }

    void blockLambdaAfterKeptBreak(Map<String, Integer> modes) {
        modes.values().stream()
            .filter(count -> count > 0)
            .forEach(count -> {
                this.current = count;
            });
    }
}
