def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains('java-formatter failed with exit code 2')
assert read('src/main/java/demo/App.java') == """class Broken {
"""
