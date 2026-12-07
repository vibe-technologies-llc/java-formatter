package fixtures.imports;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.*;

class WildcardsWithoutIndex {

    List<Set<String>> names = new ArrayList<>();
    Map<String, Function<String, Integer>> lookups = new HashMap<>();
}
