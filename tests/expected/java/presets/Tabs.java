package fixtures.presets;

import org.w3c.dom.Node;

import javax.annotation.processing.Processor;
import java.util.List;
import java.util.Map;

import static java.util.Objects.requireNonNull;

public class Tabs {

	private final Map<String, List<Processor>> processors = Map.of();
	private Node node;

	public int describeTheProcessorsInAVeryLongMethodName(String name,
	                                                      int limit,
	                                                      boolean verbose) {
		int total = requireNonNull(name).length()
			+ limit * 2
			+ (verbose ? processors.size() : 0)
			+ node.hashCode();

		switch (total) {
		case 0 -> total = 1;
		default -> total = 2;
		}
		return total;
	}
}
