package javaformatter.maven;

import org.apache.maven.plugin.MojoExecutionException;

import java.io.File;
import java.util.List;
import java.util.stream.Collectors;

public final class FormatterNotFoundException extends MojoExecutionException {
    private static final long serialVersionUID = 1L;

    public FormatterNotFoundException(String executable, List<File> searched) {
        super(message(executable, searched));
    }

    private static String message(String executable, List<File> searched) {
        String locations = searched
                .stream()
                .map(file -> "  " + file.getPath())
                .collect(Collectors.joining(System.lineSeparator()));

        return String.join(
                System.lineSeparator(),
                "java-formatter was not found as '" + executable + "'. Looked in:",
                locations,
                "Install it with `cargo install --path <java-formatter checkout>`, or set <executable>" +
                        " (or the java-formatter.executable property) to the binary.");
    }
}
